use crate::platform::system_memory::{self, Snapshot};
use eframe::egui;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const MIB: usize = 1024 * 1024;
const UNKNOWN_BUDGET: usize = 256 * MIB;
const RECOVERY_STEP: usize = 64 * MIB;
const RECOVERY_SAMPLES: u8 = 5;

pub struct Monitor {
    samples: Arc<Mutex<Samples>>,
    _stop: Option<mpsc::Sender<()>>,
}

#[derive(Default)]
struct Samples {
    latest: Option<Option<Snapshot>>,
    notified: bool,
    watch_budget: bool,
    pressure: bool,
    recovering: bool,
}

impl Monitor {
    pub fn new(ctx: egui::Context) -> Self {
        let samples = Arc::new(Mutex::new(Samples::default()));
        let worker_samples = Arc::clone(&samples);
        let (stop, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("memory-monitor".into())
            .spawn(move || {
                let mut shown: Option<Option<Snapshot>> = None;
                loop {
                    let sample = system_memory::snapshot();
                    let wake = {
                        let mut samples = worker_samples.lock().unwrap();
                        samples.latest = Some(sample);
                        let wake = !samples.notified && samples.should_wake(shown, sample);
                        samples.notified |= wake;
                        wake
                    };
                    if wake {
                        shown = Some(sample);
                        ctx.request_repaint();
                    }
                    if receiver.recv_timeout(Duration::from_secs(1))
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            });
        Self {
            samples,
            _stop: spawned.ok().map(|_| stop),
        }
    }

    pub fn take(&self) -> Option<Option<Snapshot>> {
        let mut samples = self.samples.lock().unwrap();
        samples.notified = false;
        samples.latest.take()
    }

    pub fn set_interest(&self, watch_budget: bool, policy: &Policy) {
        let mut samples = self.samples.lock().unwrap();
        samples.watch_budget = watch_budget;
        samples.pressure = policy.pressure;
        samples.recovering = policy.healthy_samples > 0;
    }

    #[cfg(test)]
    pub fn disabled() -> Self {
        Self {
            samples: Arc::new(Mutex::new(Samples::default())),
            _stop: None,
        }
    }
}

const REPAINT_STEP: u64 = 32 * MIB as u64;

impl Samples {
    fn should_wake(&self, shown: Option<Option<Snapshot>>, sample: Option<Snapshot>) -> bool {
        let Some(shown) = shown else { return true };
        match (shown, sample) {
            (Some(shown), Some(sample)) => {
                if self.pressure {
                    self.recovering || sample.available >= recovery_threshold(sample.total)
                } else {
                    sample.available <= reserve(sample.total)
                        || (self.watch_budget
                            && (shown.total != sample.total
                                || shown.available.abs_diff(sample.available) >= REPAINT_STEP))
                }
            }
            (shown, sample) => shown.is_some() != sample.is_some(),
        }
    }
}

fn reserve(total: u64) -> u64 {
    (total / 10).max(256 * MIB as u64)
}

fn recovery_threshold(total: u64) -> u64 {
    reserve(total).saturating_add((total / 20).max(128 * MIB as u64))
}

pub struct Policy {
    ceiling: usize,
    sampled: bool,
    sample_valid: bool,
    pressure: bool,
    healthy_samples: u8,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            ceiling: UNKNOWN_BUDGET,
            sampled: false,
            sample_valid: false,
            pressure: false,
            healthy_samples: 0,
        }
    }
}

impl Policy {
    pub fn budget(&self, configured: usize) -> usize {
        configured.min(self.ceiling)
    }

    pub fn background_allowed(&self) -> bool {
        self.sample_valid && !self.pressure
    }

    pub fn observe(&mut self, snapshot: Option<Snapshot>, cached: usize) {
        let Some(snapshot) = snapshot.filter(|s| s.total > 0 && s.available <= s.total) else {
            self.sample_valid = false;
            self.healthy_samples = 0;
            self.ceiling = self.ceiling.min(UNKNOWN_BUDGET);
            return;
        };
        self.sample_valid = true;
        let reserve = reserve(snapshot.total);
        if snapshot.available <= reserve {
            self.pressure = true;
            self.sampled = true;
            self.healthy_samples = 0;
            self.ceiling = 0;
            return;
        }
        if self.pressure {
            if snapshot.available < recovery_threshold(snapshot.total) {
                self.healthy_samples = 0;
                return;
            }
            self.healthy_samples += 1;
            if self.healthy_samples < RECOVERY_SAMPLES {
                return;
            }
            self.pressure = false;
            self.healthy_samples = 0;
        }
        let headroom = (snapshot.available - reserve) / 4;
        let target = (cached as u64)
            .saturating_add(headroom)
            .min(snapshot.total / 4)
            .min(usize::MAX as u64) as usize;
        self.ceiling = if self.sampled {
            target.min(self.ceiling.saturating_add(RECOVERY_STEP))
        } else {
            target
        };
        self.sampled = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(available_mib: u64) -> Option<Snapshot> {
        Some(Snapshot {
            total: 16 * 1024 * MIB as u64,
            available: available_mib * MIB as u64,
        })
    }

    #[test]
    fn idle_windows_wake_only_for_memory_changes_the_policy_can_act_on() {
        let mut samples = Samples::default();
        let shown = Some(memory(4096));
        assert!(samples.should_wake(None, memory(4096)));
        assert!(!samples.should_wake(shown, memory(8192)));
        assert!(samples.should_wake(shown, memory(1024)));
        assert!(samples.should_wake(shown, None));
        assert!(samples.should_wake(Some(None), memory(4096)));
        assert!(!samples.should_wake(Some(None), None));

        samples.watch_budget = true;
        assert!(!samples.should_wake(shown, memory(4096 - 31)));
        assert!(samples.should_wake(shown, memory(4096 - 32)));
        samples.watch_budget = false;
        samples.pressure = true;
        assert!(!samples.should_wake(Some(memory(1024)), memory(1024)));
        assert!(!samples.should_wake(Some(memory(1024)), memory(2000)));
        assert!(samples.should_wake(Some(memory(8192)), memory(8192)));
        samples.recovering = true;
        assert!(samples.should_wake(Some(memory(8192)), memory(2000)));
    }

    #[test]
    fn pressure_overrides_user_limit_and_recovery_is_delayed_and_gradual() {
        let mut policy = Policy::default();
        policy.observe(memory(12 * 1024), 0);
        assert_eq!(policy.budget(2048 * MIB), 2048 * MIB);
        policy.observe(memory(500), 1800 * MIB);
        assert_eq!(policy.budget(2048 * MIB), 0);
        assert!(!policy.background_allowed());
        for _ in 0..4 {
            policy.observe(memory(8 * 1024), 20 * MIB);
            assert!(!policy.background_allowed());
        }
        policy.observe(memory(8 * 1024), 20 * MIB);
        assert!(policy.background_allowed());
        assert_eq!(policy.budget(2048 * MIB), 64 * MIB);
        policy.observe(memory(8 * 1024), 20 * MIB);
        assert_eq!(policy.budget(2048 * MIB), 128 * MIB);
        assert_eq!(policy.budget(32 * MIB), 32 * MIB);
    }

    #[test]
    fn recovery_hysteresis_and_failed_samples_do_not_restart_prefetch() {
        let mut policy = Policy::default();
        policy.observe(memory(100), 300 * MIB);
        for _ in 0..4 {
            policy.observe(memory(8192), 20 * MIB);
        }
        policy.observe(memory(2000), 20 * MIB);
        policy.observe(memory(8192), 20 * MIB);
        assert!(!policy.background_allowed());
        policy.observe(None, 20 * MIB);
        for _ in 0..4 {
            policy.observe(memory(8192), 20 * MIB);
        }
        assert!(!policy.background_allowed());
        assert_eq!(policy.budget(2048 * MIB), 0);
    }

    #[test]
    fn unknown_memory_is_conservative_and_small_devices_reduce_the_budget() {
        let mut policy = Policy::default();
        assert!(!policy.background_allowed());
        assert_eq!(policy.budget(2048 * MIB), 256 * MIB);
        policy.observe(
            Some(Snapshot {
                total: 2 * 1024 * MIB as u64,
                available: 1024 * MIB as u64,
            }),
            0,
        );
        assert_eq!(policy.budget(2048 * MIB), 192 * MIB);
        assert!(policy.background_allowed());
        policy.observe(None, 0);
        assert!(!policy.background_allowed());
        assert_eq!(policy.budget(2048 * MIB), 192 * MIB);
    }
}
