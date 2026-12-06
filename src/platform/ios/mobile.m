#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#import <PhotosUI/PhotosUI.h>
#import <objc/runtime.h>
#include <fcntl.h>
#include <errno.h>
#include <math.h>
#include <stdbool.h>
#include <os/proc.h>
#include <mach/mach.h>
#include <unistd.h>
#include <sys/stat.h>

extern bool nabi_mobile_import_begin(void);
extern bool nabi_mobile_import_begin_folder(void);
extern void nabi_mobile_import_pending(void);
extern void nabi_mobile_settings_import(int fd);
extern void nabi_mobile_export_result(bool saved);
extern bool nabi_mobile_import_file(int fd, const char *name);
extern bool nabi_mobile_import_deferred(const char *name, const char *token, uint64_t bytes, double modified,
                                        int resource_type, double content_modified, const char *deleteToken);
extern void nabi_mobile_import_error(const char *message);
extern void nabi_mobile_import_finish(void);
extern void nabi_mobile_import_source(const char *id, const char *name);
extern void nabi_mobile_window_mode_changed(int state);
extern void nabi_ios_toolbar_action(const char *command);
extern void nabi_ios_toolbar_environment_changed(void);
extern void nabi_mobile_reserved_regions_changed(const float *bounds, size_t count);
extern void nabi_mobile_access_changed(void);
extern void nabi_mobile_access_resumed(void);
extern void nabi_mobile_access_action_result(int action, bool success);
extern void nabi_mobile_photo_error(int reason);
extern size_t nabi_mobile_text(const char *key, unsigned short *output, size_t capacity);
extern int nabi_mobile_photo_status(void);
extern bool nabi_photos_is_collection(NSString *identifier);
extern void nabi_photos_open(NSString *identifier, void (^completion)(void));
extern int nabi_photos_read(NSString *token, int fd, uint64_t limit, bool (*live)(void *), void *context);

@interface NabiSceneDelegate : UIResponder <UIWindowSceneDelegate>
@end

@implementation NabiSceneDelegate
- (void)sceneDidBecomeActive:(UIScene *)scene {
    (void)scene;
    nabi_mobile_access_resumed();
}
@end

bool nabi_mobile_memory(uint64_t *total, uint64_t *available) {
    @autoreleasepool {
        uint64_t headroom = os_proc_available_memory();
        task_vm_info_data_t task = {0};
        mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
        if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&task, &count) != KERN_SUCCESS) return false;
        uint64_t physical = NSProcessInfo.processInfo.physicalMemory;
        if (!physical || UINT64_MAX - headroom < task.phys_footprint) return false;
        *total = MIN(physical, headroom + task.phys_footprint);
        *available = MIN(headroom, *total);
        mach_port_t host = mach_host_self();
        vm_statistics_data_t vm = {0};
        mach_msg_type_number_t vm_count = HOST_VM_INFO_COUNT;
        vm_size_t page = 0;
        if (host && host_page_size(host, &page) == KERN_SUCCESS &&
            host_statistics(host, HOST_VM_INFO, (host_info_t)&vm, &vm_count) == KERN_SUCCESS) {
            uint64_t free_pages = (uint64_t)vm.free_count + vm.inactive_count;
            if (page && free_pages <= UINT64_MAX / page) {
#if TARGET_OS_SIMULATOR
                if (!headroom) {
                    *total = physical;
                    *available = physical;
                }
#endif
                *available = MIN(*available, free_pages * page);
            }
        }
        if (host) mach_port_deallocate(mach_task_self(), host);
        return *total > 0;
    }
}

static UIWindow *nabi_window(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        for (UIWindow *window in ((UIWindowScene *)scene).windows) if (window.isKeyWindow) return window;
    }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    for (UIWindow *window in UIApplication.sharedApplication.windows) if (window.isKeyWindow) return window;
#pragma clang diagnostic pop
    return nil;
}

const char *nabi_mobile_path(int kind) {
    static NSString *paths[3];
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        paths[0] = [NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory, NSUserDomainMask, YES) firstObject];
        paths[1] = [NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, YES) firstObject];
        paths[2] = NSBundle.mainBundle.resourcePath;
    });
    return kind >= 0 && kind < 3 ? paths[kind].UTF8String : NULL;
}

const char *nabi_mobile_font(void) {
    static NSString *path;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        CTFontRef font = CTFontCreateWithName(CFSTR("AppleSDGothicNeo-Regular"), 14., NULL);
        if (font) {
            NSURL *url = CFBridgingRelease(CTFontCopyAttribute(font, kCTFontURLAttribute));
            path = url.path;
            CFRelease(font);
        }
    });
    return path.UTF8String;
}

static UIInterfaceOrientationMask nabi_orientations = UIInterfaceOrientationMaskAll;
static UIInterfaceOrientation nabi_system_orientation = UIInterfaceOrientationUnknown;
static __weak UIWindowScene *nabi_orientation_scene;
static BOOL nabi_immersive;
static int nabi_window_mode = -2;
static void nabi_apply_orientation(UIViewController *controller, UIWindow *window,
                                   UIInterfaceOrientationMask restoreOrientation);

static int nabi_detect_window_mode(UIWindow *window) {
    UIScreen *screen = window.screen;
    if (!window || !screen || !window.rootViewController) return -1;
    CGRect frame = [window convertRect:window.bounds toCoordinateSpace:screen.coordinateSpace];
    CGRect display = screen.coordinateSpace.bounds;
    if (!isfinite(frame.origin.x) || !isfinite(frame.origin.y) ||
        !isfinite(frame.size.width) || !isfinite(frame.size.height) ||
        !isfinite(display.origin.x) || !isfinite(display.origin.y) ||
        !isfinite(display.size.width) || !isfinite(display.size.height) ||
        CGRectIsEmpty(frame) || CGRectIsEmpty(display)) return -1;
    CGFloat tolerance = 1. / MAX(screen.scale, 1.);
    BOOL fillsDisplay = fabs(CGRectGetMinX(frame) - CGRectGetMinX(display)) <= tolerance &&
        fabs(CGRectGetMinY(frame) - CGRectGetMinY(display)) <= tolerance &&
        fabs(CGRectGetMaxX(frame) - CGRectGetMaxX(display)) <= tolerance &&
        fabs(CGRectGetMaxY(frame) - CGRectGetMaxY(display)) <= tolerance;
    return fillsDisplay ? 0 : 1;
}

static BOOL nabi_has_hinge;
static int nabi_orientation_policy(UIWindow *window) {
    int mode = nabi_detect_window_mode(window);
    UITraitCollection *traits = window.traitCollection;
    if (mode == 0 && nabi_has_hinge && traits.userInterfaceIdiom == UIUserInterfaceIdiomPhone &&
        traits.horizontalSizeClass == UIUserInterfaceSizeClassRegular &&
        traits.verticalSizeClass == UIUserInterfaceSizeClassRegular) return 2;
    return mode;
}

static void nabi_publish_window_mode(UIWindow *window) {
    int state = nabi_orientation_policy(window);
    if (state == nabi_window_mode) return;
    nabi_window_mode = state;
    if (state > 0 && nabi_orientations != UIInterfaceOrientationMaskAll) {
        nabi_orientations = UIInterfaceOrientationMaskAll;
        if (window.rootViewController) nabi_apply_orientation(window.rootViewController, window, 0);
    }
    nabi_mobile_window_mode_changed(state);
}

static void nabi_schedule_window_mode_refresh(void);
static char nabi_geometry_observation;

@interface NabiWindowModeObserver : UIView
@property(nonatomic, weak) UIWindowScene *observedScene;
@end

@implementation NabiWindowModeObserver
- (void)publishReservedRegions {
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 270100
    if (@available(iOS 27.1, *)) {
        NSMutableData *bounds = [NSMutableData data];
        CGFloat scale = self.traitCollection.displayScale;
        for (UIViewReservedRegionKind *kind in @[UIViewReservedRegionKind.divisionRegionKind,
                                                  UIViewReservedRegionKind.occlusionRegionKind]) {
            for (UIViewReservedRegion *region in [self reservedRegionsOfKind:kind]) {
                CGRect rect = [self convertRect:region.frame toView:self.window];
                CGRect windowBounds = self.window.bounds;
                if (nabi_immersive && [kind isEqual:UIViewReservedRegionKind.occlusionRegionKind] &&
                    windowBounds.size.width > windowBounds.size.height &&
                    CGRectGetMinX(rect) >= CGRectGetMaxX(windowBounds) - self.window.safeAreaInsets.right &&
                    CGRectGetMaxX(rect) >= CGRectGetMaxX(windowBounds)) continue;
                float edges[] = {CGRectGetMinX(rect) * scale, CGRectGetMinY(rect) * scale,
                                 CGRectGetMaxX(rect) * scale, CGRectGetMaxY(rect) * scale};
                [bounds appendBytes:edges length:sizeof(edges)];
            }
        }
        nabi_mobile_reserved_regions_changed(bounds.bytes, bounds.length / (4 * sizeof(float)));
    }
#endif
}
- (void)updateConstraints {
    [self publishReservedRegions];
    [super updateConstraints];
}
- (void)updateSceneObservation {
    if (@available(iOS 16.0, *)) {
        UIWindowScene *scene = self.window.windowScene;
        if (scene == self.observedScene) return;
        [self.observedScene removeObserver:self forKeyPath:@"effectiveGeometry" context:&nabi_geometry_observation];
        self.observedScene = scene;
        [scene addObserver:self forKeyPath:@"effectiveGeometry" options:0 context:&nabi_geometry_observation];
    }
}
- (void)didMoveToWindow {
    [super didMoveToWindow];
    [self updateSceneObservation];
    if (self.window) [self setNeedsUpdateConstraints];
    else nabi_mobile_reserved_regions_changed(NULL, 0);
    nabi_schedule_window_mode_refresh();
}
- (void)layoutSubviews {
    [super layoutSubviews];
    [self updateSceneObservation];
    nabi_schedule_window_mode_refresh();
}
- (void)safeAreaInsetsDidChange {
    [super safeAreaInsetsDidChange];
    [self updateSceneObservation];
    nabi_schedule_window_mode_refresh();
}
- (void)windowEnvironmentDidChange:(NSNotification *)notification {
    (void)notification;
    nabi_schedule_window_mode_refresh();
}
- (void)observeValueForKeyPath:(NSString *)keyPath ofObject:(id)object
                       change:(NSDictionary<NSKeyValueChangeKey,id> *)change context:(void *)context {
    if (context == &nabi_geometry_observation) {
        nabi_schedule_window_mode_refresh();
    } else {
        [super observeValueForKeyPath:keyPath ofObject:object change:change context:context];
    }
}
- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [self.observedScene removeObserver:self forKeyPath:@"effectiveGeometry" context:&nabi_geometry_observation];
}
@end

static NabiWindowModeObserver *nabi_window_observer;
static void nabi_track_window(UIWindow *window) {
    if (!nabi_window_observer) {
        nabi_window_observer = [[NabiWindowModeObserver alloc] initWithFrame:CGRectZero];
        nabi_window_observer.opaque = NO;
        nabi_window_observer.userInteractionEnabled = NO;
        nabi_window_observer.isAccessibilityElement = NO;
        nabi_window_observer.accessibilityElementsHidden = YES;
        nabi_window_observer.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 270100
        if (@available(iOS 27.1, *)) {
            [nabi_window_observer addInteraction:[[UIHingeInteraction alloc] initWithUpdateHandler:
                ^(__unused UIHingeInteraction *interaction, UIHingeInteractionUpdate *update) {
                    BOOL hasHinge = update.hinge != nil;
                    if (nabi_has_hinge != hasHinge) {
                        nabi_has_hinge = hasHinge;
                        nabi_schedule_window_mode_refresh();
                    }
                }]];
            [nabi_window_observer registerForTraitChanges:UITraitCollection.systemTraitsAffectingVerticalBarEdge
                withHandler:^(__unused id<UITraitEnvironment> environment, __unused UITraitCollection *previous) {
                    nabi_schedule_window_mode_refresh();
                }];
        }
#endif
        for (NSNotificationName name in @[
            UIApplicationDidBecomeActiveNotification, UIWindowDidBecomeKeyNotification,
            UIScreenDidConnectNotification, UIScreenDidDisconnectNotification, UIScreenModeDidChangeNotification
        ]) {
            [NSNotificationCenter.defaultCenter addObserver:nabi_window_observer
                selector:@selector(windowEnvironmentDidChange:) name:name object:nil];
        }
    }
    if (nabi_window_observer.window != window) {
        [nabi_window_observer removeFromSuperview];
        if (window) {
            nabi_window_observer.frame = window.bounds;
            [window insertSubview:nabi_window_observer atIndex:0];
        }
        nabi_publish_window_mode(window);
    } else if (nabi_window_mode == -2) {
        nabi_publish_window_mode(window);
    }
}

@interface NabiViewerNavigationController : UINavigationController
@end
@implementation NabiViewerNavigationController
- (UIInterfaceOrientationMask)supportedInterfaceOrientations { return nabi_orientations; }
- (BOOL)prefersHomeIndicatorAutoHidden { return nabi_immersive; }
@end

static __weak NabiViewerNavigationController *nabi_navigation;
static BOOL nabi_vertical_toolbar;
static void nabi_refresh_toolbar_host(UIWindow *window) {
    BOOL vertical = NO;
#if __IPHONE_OS_VERSION_MAX_ALLOWED >= 270100
    if (@available(iOS 27.1, *)) {
        UIViewController *root = window.rootViewController;
        BOOL prefersVertical = window.traitCollection.verticalBarEdge != UIVerticalBarEdgeUnspecified;
        if (prefersVertical && [root isKindOfClass:NSClassFromString(@"WinitUIViewController")]
            && !root.presentedViewController) {
            window.rootViewController = nil;
            NabiViewerNavigationController *nav = [[NabiViewerNavigationController alloc] initWithRootViewController:root];
            nav.navigationBarHidden = YES;
            nav.toolbarHidden = YES;
            window.rootViewController = nav;
            nabi_navigation = nav;
        }
        vertical = prefersVertical && nabi_navigation && window.rootViewController == nabi_navigation;
    }
#endif
    if (nabi_vertical_toolbar != vertical) {
        nabi_vertical_toolbar = vertical;
        if (!vertical) nabi_navigation.toolbarHidden = YES;
        nabi_ios_toolbar_environment_changed();
    }
}

bool nabi_ios_vertical_toolbar_available(void) { return nabi_vertical_toolbar; }

static UIImage *nabi_workflow_icon(void) {
    UIGraphicsImageRenderer *renderer = [[UIGraphicsImageRenderer alloc] initWithSize:CGSizeMake(24, 24)];
    UIImage *image = [renderer imageWithActions:^(UIGraphicsImageRendererContext *context) {
        CGContextRef cg = context.CGContext;
        CGContextTranslateCTM(cg, 12., 12.);
        UIBezierPath *border = [UIBezierPath bezierPathWithRoundedRect:CGRectMake(-10., -8., 20., 16.)
                                                         cornerRadius:3.];
        border.lineWidth = 1.6;
        [border stroke];

        CGContextSetLineWidth(cg, 1.6);
        CGContextSetLineCap(cg, kCGLineCapRound);
        CGContextSetLineJoin(cg, kCGLineJoinRound);
        CGContextMoveToPoint(cg, -5.2, 3.2);
        CGContextAddLineToPoint(cg, -2.6, -3.2);
        CGContextAddLineToPoint(cg, 0., 3.2);
        CGContextMoveToPoint(cg, -4.25, 0.91);
        CGContextAddLineToPoint(cg, -0.95, 0.91);
        CGContextMoveToPoint(cg, 3.83, -3.2);
        CGContextAddLineToPoint(cg, 3.83, 3.2);
        for (CGFloat y = -3.2; y <= 3.2; y += 6.4) {
            CGContextMoveToPoint(cg, 2.46, y);
            CGContextAddLineToPoint(cg, 5.2, y);
        }
        CGContextStrokePath(cg);
    }];
    return [image imageWithRenderingMode:UIImageRenderingModeAlwaysTemplate];
}

void nabi_ios_set_toolbar_items(const unsigned char *bytes, size_t length) {
    NabiViewerNavigationController *nav = nabi_navigation;
    if (!nav) return;
    NSArray *rows = [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:bytes length:length]
                                                    options:0 error:NULL];
    NSDictionary *symbols = @{
        @"spread": @"rectangle.portrait", @"spread-ltr": @"book.pages",
        @"spread-rtl": @"book.pages.fill", @"random": @"shuffle", @"slideshow": @"play.rectangle",
        @"share": @"square.and.arrow.up", @"metadata": @"info.circle", @"reveal": @"folder",
        @"clear-selection": @"xmark.circle", @"undo-trash": @"arrow.uturn.backward",
        @"select-all": @"checkmark.circle", @"trash": @"trash", @"bookmark": @"bookmark"
    };
    NSMutableArray *items = [NSMutableArray arrayWithCapacity:rows.count];
    for (NSDictionary *row in rows) {
        NSString *command = row[@"id"];
        BOOL aiWorkflow = [command isEqualToString:@"ai-workflow"];
        NSString *symbol = [command isEqualToString:@"slideshow"] && [row[@"active"] boolValue]
            ? @"pause.rectangle" : symbols[row[@"icon"]];
        UIImage *image = aiWorkflow ? nabi_workflow_icon() : [UIImage systemImageNamed:symbol];
        UIAction *action = [UIAction actionWithTitle:row[@"title"] image:image identifier:nil
            handler:^(__unused UIAction *sender) { nabi_ios_toolbar_action(command.UTF8String); }];
        UIBarButtonItem *item = [[UIBarButtonItem alloc] initWithPrimaryAction:action];
        item.accessibilityLabel = row[@"title"];
        item.enabled = [row[@"enabled"] boolValue];
        item.selected = [row[@"active"] boolValue];
        item.accessibilityIdentifier = command;
        [items addObject:item];
    }
    nav.topViewController.toolbarItems = items;
    nav.toolbarHidden = !nabi_vertical_toolbar || items.count == 0;
}

static void nabi_schedule_window_mode_refresh(void) {
    static BOOL pending;
    if (pending) return;
    pending = YES;
    dispatch_async(dispatch_get_main_queue(), ^{
        pending = NO;
        UIWindow *window = nabi_window();
        nabi_refresh_toolbar_host(window);
        nabi_track_window(window);
        if (window) [nabi_window_observer publishReservedRegions];
        nabi_publish_window_mode(window);
    });
}

static UIInterfaceOrientationMask nabi_supported_orientations(id self, SEL command) {
    (void)self; (void)command; return nabi_orientations;
}
static BOOL nabi_home_indicator_hidden(id self, SEL command) {
    (void)self; (void)command; return nabi_immersive;
}
static void nabi_apply_orientation(UIViewController *controller, UIWindow *window,
                                   UIInterfaceOrientationMask restoreOrientation) {
    if (@available(iOS 16.0, *)) {
        [controller setNeedsUpdateOfSupportedInterfaceOrientations];
        if (window.windowScene) {
            UIInterfaceOrientationMask requested = restoreOrientation ?: nabi_orientations;
            UIWindowSceneGeometryPreferencesIOS *preferences =
                requested == UIInterfaceOrientationMaskAll
                ? [[UIWindowSceneGeometryPreferencesIOS alloc] init]
                : [[UIWindowSceneGeometryPreferencesIOS alloc] initWithInterfaceOrientations:requested];
            [window.windowScene requestGeometryUpdateWithPreferences:preferences errorHandler:^(NSError *error) {
                NSLog(@"NABI View: orientation request denied (%@:%ld)", error.domain, (long)error.code);
            }];
        }
    } else {
        [UIViewController attemptRotationToDeviceOrientation];
    }
}
static UIViewController *nabi_controller(UIWindow *window, BOOL applyInitialOrientation) {
    static Class installed;
    static __weak UIViewController *initializedController;
    nabi_track_window(window);
    UIViewController *controller = window.rootViewController;
    if (!controller) return nil;
    Class cls = object_getClass(controller);
    if (cls != installed && ![controller isKindOfClass:NabiViewerNavigationController.class]) {
        class_replaceMethod(cls, @selector(supportedInterfaceOrientations), (IMP)nabi_supported_orientations, "Q@:");
        class_replaceMethod(cls, @selector(prefersHomeIndicatorAutoHidden), (IMP)nabi_home_indicator_hidden, "B@:");
        installed = cls;
    }
    if (controller != initializedController) {
        initializedController = controller;
        if (applyInitialOrientation) nabi_apply_orientation(controller, window, 0);
    }
    return controller;
}

void nabi_mobile_set_orientation(int mode) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIWindow *window = nabi_window();
        nabi_track_window(window);
        int windowMode = nabi_orientation_policy(window);
        int effectiveMode = windowMode == 0 ? mode : 0;
        UIWindowScene *scene = window.windowScene;
        if (scene != nabi_orientation_scene) {
            nabi_orientation_scene = scene;
            nabi_system_orientation = UIInterfaceOrientationUnknown;
        }
        BOOL wasAuto = nabi_orientations == UIInterfaceOrientationMaskAll;
        if (wasAuto && effectiveMode != 0 && windowMode == 0) {
            if (@available(iOS 16.0, *)) {
                nabi_system_orientation = scene.effectiveGeometry.interfaceOrientation;
            } else {
                nabi_system_orientation = scene.interfaceOrientation;
            }
        }
        UIInterfaceOrientationMask restoreOrientation = 0;
        if (!wasAuto && effectiveMode == 0 && windowMode == 0 &&
            (UIInterfaceOrientationIsPortrait(nabi_system_orientation) ||
             UIInterfaceOrientationIsLandscape(nabi_system_orientation))) {
            restoreOrientation = (UIInterfaceOrientationMask)1 << nabi_system_orientation;
        }
        nabi_orientations = effectiveMode == 1 ? (UIInterfaceOrientationMaskPortrait | UIInterfaceOrientationMaskPortraitUpsideDown)
            : effectiveMode == 2 ? UIInterfaceOrientationMaskLandscape : UIInterfaceOrientationMaskAll;
        UIViewController *controller = nabi_controller(window, NO);
        if (controller) nabi_apply_orientation(controller, window, restoreOrientation);
        nabi_publish_window_mode(window);
    });
}

void nabi_mobile_set_immersive(bool enabled) {
    dispatch_async(dispatch_get_main_queue(), ^{
        nabi_immersive = enabled;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        [UIApplication.sharedApplication setStatusBarHidden:enabled withAnimation:UIStatusBarAnimationFade];
#pragma clang diagnostic pop
        UIViewController *controller = nabi_controller(nabi_window(), YES);
        [controller setNeedsUpdateOfHomeIndicatorAutoHidden];
        [nabi_window_observer setNeedsUpdateConstraints];
    });
}

static UIViewController *nabi_presenter(void) {
    UIViewController *presenter = nabi_window().rootViewController;
    while (presenter.presentedViewController) presenter = presenter.presentedViewController;
    return presenter;
}

static NSString *nabi_text(const char *key) {
    size_t length = nabi_mobile_text(key, NULL, 0);
    if (!length || length > 16384) return [NSString stringWithUTF8String:key];
    NSMutableData *data = [NSMutableData dataWithLength:length * sizeof(unichar)];
    size_t written = nabi_mobile_text(key, data.mutableBytes, length);
    return written == length ? [[NSString alloc] initWithCharacters:data.bytes length:length]
        : [NSString stringWithUTF8String:key];
}

static void nabi_share(const unsigned short *text, int length, BOOL disposable) {
    if (length < 0) return;
    NSString *path = [[NSString alloc] initWithCharacters:text length:(NSUInteger)length];
    dispatch_async(dispatch_get_main_queue(), ^{
        UIViewController *presenter = nabi_presenter();
        if (!presenter) {
            if (disposable) [NSFileManager.defaultManager removeItemAtPath:path error:nil];
            return;
        }
        UIActivityViewController *sheet = [[UIActivityViewController alloc]
            initWithActivityItems:@[[NSURL fileURLWithPath:path]] applicationActivities:nil];
        CGRect bounds = presenter.view.bounds;
        sheet.popoverPresentationController.sourceView = presenter.view;
        sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(bounds), CGRectGetMaxY(bounds) - 48., 1., 1.);
        if (disposable) sheet.completionWithItemsHandler = ^(UIActivityType type, BOOL completed, NSArray *items, NSError *error) {
            (void)type; (void)completed; (void)items; (void)error;
            [NSFileManager.defaultManager removeItemAtPath:path error:nil];
        };
        [presenter presentViewController:sheet animated:YES completion:nil];
    });
}

void nabi_mobile_share(const unsigned short *text, int length) { nabi_share(text, length, NO); }
void nabi_mobile_share_owned(const unsigned short *text, int length) { nabi_share(text, length, YES); }

void nabi_mobile_safe_area(float *out) {
    UIWindow *window = nabi_window();
    nabi_controller(window, YES);
    UIEdgeInsets systemInsets = window.safeAreaInsets;
    UIEdgeInsets insets = nabi_navigation && window.rootViewController == nabi_navigation
        ? nabi_navigation.topViewController.view.safeAreaInsets : systemInsets;
    if (insets.bottom <= systemInsets.bottom) insets.bottom = 0.;
    CGSize size = window.bounds.size;
    if (size.width > size.height && insets.right <= systemInsets.right) insets.right = 0.;
    CGFloat scale = window.screen.scale ?: 1.;
    out[0] = insets.top * scale; out[1] = insets.right * scale;
    out[2] = insets.bottom * scale; out[3] = insets.left * scale;
}

void nabi_mobile_keep_awake(bool enabled) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIApplication.sharedApplication.idleTimerDisabled = enabled && UIApplication.sharedApplication.applicationState == UIApplicationStateActive;
    });
}

@interface NabiDocumentPicker : NSObject <UIDocumentPickerDelegate>
@property(nonatomic) BOOL busy;
@property(nonatomic) BOOL folder;
@property(nonatomic) BOOL discoverKind;
@property(nonatomic, copy) NSString *reconnecting;
@end

static BOOL nabi_valid_source_id(NSString *identifier) {
    if (identifier.length < 8 || identifier.length > 64) return NO;
    NSCharacterSet *allowed = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-"];
    return [identifier rangeOfCharacterFromSet:allowed.invertedSet].location == NSNotFound;
}

static NSString *nabi_grants_path(void) {
    NSString *directory = [NSString stringWithUTF8String:nabi_mobile_path(0)];
    [NSFileManager.defaultManager createDirectoryAtPath:directory withIntermediateDirectories:YES attributes:nil error:nil];
    return [directory stringByAppendingPathComponent:@"document-grants.plist"];
}

static NSMutableDictionary *nabi_grants(void) {
    NSData *data = [NSData dataWithContentsOfFile:nabi_grants_path() options:NSDataReadingMappedIfSafe error:nil];
    if (data.length > 8 * 1024 * 1024) return [NSMutableDictionary new];
    id values = data ? [NSPropertyListSerialization propertyListWithData:data options:NSPropertyListMutableContainers format:nil error:nil] : nil;
    return [values isKindOfClass:NSMutableDictionary.class] ? values : [NSMutableDictionary new];
}

static BOOL nabi_write_grants(NSDictionary *grants) {
    NSData *data = [NSPropertyListSerialization dataWithPropertyList:grants format:NSPropertyListBinaryFormat_v1_0 options:0 error:nil];
    NSString *path = nabi_grants_path();
    BOOL saved = data && data.length <= 8 * 1024 * 1024 && [data writeToFile:path options:NSDataWritingAtomic error:nil];
    if (saved) [[NSURL fileURLWithPath:path] setResourceValue:@YES forKey:NSURLIsExcludedFromBackupKey error:nil];
    return saved;
}

static NSString *nabi_save_source(NSArray<NSURL *> *urls, BOOL folder, NSString *reconnecting) {
    if (!urls.count || urls.count > 128) return nil;
    NSMutableArray *bookmarks = [NSMutableArray new], *locations = [NSMutableArray new];
    for (NSURL *url in urls) {
        BOOL access = [url startAccessingSecurityScopedResource];
        NSData *bookmark = [url bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
            includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
        if (access) [url stopAccessingSecurityScopedResource];
        if (!bookmark) return nil;
        [bookmarks addObject:bookmark]; [locations addObject:url.absoluteString];
    }
    NSMutableDictionary *grants = nabi_grants();
    NSString *identifier = reconnecting;
    if (!identifier) {
        for (NSString *key in grants) {
            NSDictionary *record = grants[key];
            if ([record isKindOfClass:NSDictionary.class] && [record[@"folder"] boolValue] == folder && [record[@"locations"] isEqual:locations]) {
                identifier = key; break;
            }
        }
    }
    if (!identifier) identifier = NSUUID.UUID.UUIDString;
    grants[identifier] = @{@"bookmarks":bookmarks, @"locations":locations, @"folder":@(folder), @"name":urls.firstObject.lastPathComponent ?: @"Selected documents"};
    return nabi_write_grants(grants) ? identifier : nil;
}

static int nabi_document_error(NSError *error, int fileError) {
    if (fileError == EACCES || fileError == EPERM || fileError == ENOENT) return 6;
    if ([error.domain isEqualToString:NSCocoaErrorDomain] &&
        (error.code == NSFileReadNoPermissionError || error.code == NSFileNoSuchFileError ||
         error.code == NSFileReadNoSuchFileError)) return 6;
    return 7;
}

static void nabi_report_source(NSString *identifier, NSString *fallback) {
    if (!identifier) return;
    NSDictionary *record = nabi_grants()[identifier];
    if (![record isKindOfClass:NSDictionary.class]) return;
    NSString *name = [record[@"name"] isKindOfClass:NSString.class] ? record[@"name"] : fallback;
    nabi_mobile_import_source(identifier.UTF8String, name.UTF8String);
}

int nabi_mobile_read_source(const char *source, const char *item, int output, uint64_t limit,
                            bool (*live)(void *), void *context) {
    @autoreleasepool {
        if (!source || !item || !live || !live(context)) return -1;
        NSString *identifier = [NSString stringWithUTF8String:source];
        NSString *token = [NSString stringWithUTF8String:item];
        if (!nabi_valid_source_id(identifier) || !token.length) return 6;
        if (nabi_photos_is_collection(identifier)) return nabi_photos_read(token, output, limit, live, context);
        if (![token.lastPathComponent isEqualToString:token] || [@[@".", @".."] containsObject:token]) return 6;
        NSDictionary *record = nabi_grants()[identifier];
        NSArray *bookmarks = [record isKindOfClass:NSDictionary.class] ? record[@"bookmarks"] : nil;
        if (![record[@"folder"] boolValue] || ![bookmarks isKindOfClass:NSArray.class] || bookmarks.count != 1 ||
            ![bookmarks.firstObject isKindOfClass:NSData.class]) return 6;
        BOOL stale = NO;
        NSURL *folder = [NSURL URLByResolvingBookmarkData:bookmarks.firstObject options:NSURLBookmarkResolutionWithoutUI
            relativeToURL:nil bookmarkDataIsStale:&stale error:nil];
        if (!folder) return 6;
        BOOL access = [folder startAccessingSecurityScopedResource];
        NSURL *url = [folder URLByAppendingPathComponent:token isDirectory:NO];
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        NSError *error = nil;
        __block int result = 7;
        [coordinator coordinateReadingItemAtURL:url options:0 error:&error byAccessor:^(NSURL *readURL) {
            if (!live(context)) { result = -1; return; }
            int fd = open(readURL.fileSystemRepresentation, O_RDONLY | O_CLOEXEC);
            if (fd < 0) { result = nabi_document_error(nil, errno); return; }
            struct stat info;
            if (fstat(fd, &info) < 0 || !S_ISREG(info.st_mode) || info.st_size < 0 || (uint64_t)info.st_size > limit) {
                close(fd); return;
            }
            uint8_t buffer[64 * 1024];
            uint64_t bytes = 0;
            NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:15];
            while (live(context) && deadline.timeIntervalSinceNow > 0) {
                ssize_t count = read(fd, buffer, sizeof(buffer));
                if (count < 0 && errno == EINTR) continue;
                if (count < 0 || (uint64_t)count > limit - bytes) break;
                if (count == 0) { result = bytes ? 0 : 7; break; }
                size_t offset = 0;
                while (offset < (size_t)count) {
                    ssize_t written = write(output, buffer + offset, (size_t)count - offset);
                    if (written < 0 && errno == EINTR) continue;
                    if (written <= 0) break;
                    offset += (size_t)written;
                }
                if (offset != (size_t)count) break;
                bytes += (uint64_t)count;
            }
            if (!live(context)) result = -1;
            if (result == 0) {
                struct timespec times[2] = {info.st_atimespec, info.st_mtimespec};
                futimens(output, times);
            }
            close(fd);
        }];
        if (access) [folder stopAccessingSecurityScopedResource];
        return error ? nabi_document_error(error, 0) : result;
    }
}

static NSString *nabi_file_identity(NSURL *url) {
    struct stat info;
    if (lstat(url.fileSystemRepresentation, &info) != 0 || !S_ISREG(info.st_mode)) return nil;
    return [NSString stringWithFormat:@"%d:%llu:%lld:%ld", info.st_dev,
        (unsigned long long)info.st_ino, (long long)info.st_birthtimespec.tv_sec, info.st_birthtimespec.tv_nsec];
}

static NSString *nabi_file_delete_token(NSURL *url, NSString *locator) {
    NSString *identity = nabi_file_identity(url);
    return identity && locator.length ? [NSString stringWithFormat:@"%@/%@", identity, locator] : nil;
}

static void nabi_import_folder(NSURL *url, NSString *identifier) {
    BOOL access = [url startAccessingSecurityScopedResource];
    __block NSError *listError = nil;
    NSError *coordinationError = nil;
    __block NSArray<NSURL *> *items = nil;
    NSFileCoordinator *listing = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
    [listing coordinateReadingItemAtURL:url options:0 error:&coordinationError byAccessor:^(NSURL *readURL) {
        items = [NSFileManager.defaultManager contentsOfDirectoryAtURL:readURL
            includingPropertiesForKeys:@[NSURLIsRegularFileKey, NSURLFileSizeKey, NSURLContentModificationDateKey]
            options:NSDirectoryEnumerationSkipsHiddenFiles error:&listError];
    }];
    if (!nabi_mobile_import_begin_folder()) items = @[];
    nabi_report_source(identifier, url.lastPathComponent);
    int failure = 0;
    NSUInteger readable = 0;
    if (listError || coordinationError) nabi_mobile_photo_error(nabi_document_error(listError ?: coordinationError, 0));
    for (NSURL *item in items) {
        NSNumber *regular = nil;
        [item getResourceValue:&regular forKey:NSURLIsRegularFileKey error:nil];
        if (!regular.boolValue) continue;
        if (identifier) {
            NSNumber *size = nil;
            NSDate *modified = nil;
            [item getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
            [item getResourceValue:&modified forKey:NSURLContentModificationDateKey error:nil];
            readable++;
            if (!nabi_mobile_import_deferred(item.lastPathComponent.UTF8String, item.lastPathComponent.UTF8String,
                                            size.unsignedLongLongValue, modified.timeIntervalSince1970, 0, 0,
                                            nabi_file_delete_token(item, item.lastPathComponent).UTF8String)) break;
            continue;
        }
        __block BOOL more = YES;
        __block int fileError = 0;
        __block BOOL opened = NO;
        NSError *readError = nil;
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        [coordinator coordinateReadingItemAtURL:item options:0 error:&readError byAccessor:^(NSURL *readURL) {
            int fd = open(readURL.fileSystemRepresentation, O_RDONLY | O_CLOEXEC);
            if (fd >= 0) { opened = YES; more = nabi_mobile_import_file(fd, item.lastPathComponent.UTF8String); }
            else fileError = errno;
        }];
        if (opened) readable++;
        else if (readError || fileError) failure = nabi_document_error(readError, fileError);
        if (!more) break;
    }
    if (!readable && failure) nabi_mobile_photo_error(failure);
    if (access) [url stopAccessingSecurityScopedResource];
    nabi_mobile_import_finish();
}

extern bool nabi_import_bookmarked_file(int fd, const char *name, const char *bookmark);

static void nabi_import_documents(NSArray<NSURL *> *urls, NSString *identifier) {
    BOOL ok = nabi_mobile_import_begin();
    nabi_report_source(identifier, urls.firstObject.lastPathComponent ?: @"Selected documents");
    if (urls.count > 128) { nabi_mobile_import_error("Select at most 128 documents."); ok = NO; }
    for (NSURL *url in urls) {
        if (!ok) break;
        BOOL access = [url startAccessingSecurityScopedResource];
        NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
        NSError *error = nil;
        __block BOOL copied = NO;
        __block int fileError = 0;
        [coordinator coordinateReadingItemAtURL:url options:0 error:&error byAccessor:^(NSURL *readURL) {
            int fd = open(readURL.fileSystemRepresentation, O_RDONLY | O_CLOEXEC);
            if (fd >= 0) {
                NSData *bookmark = [url bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
                    includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
                copied = nabi_import_bookmarked_file(fd, url.lastPathComponent.UTF8String,
                    nabi_file_delete_token(readURL, [bookmark base64EncodedStringWithOptions:0]).UTF8String);
            }
            else fileError = errno;
        }];
        if (access) [url stopAccessingSecurityScopedResource];
        if (error || fileError) nabi_mobile_photo_error(nabi_document_error(error, fileError));
        ok = copied && error == nil;
    }
    nabi_mobile_import_finish();
}

@implementation NabiDocumentPicker
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    (void)controller;
    BOOL reconnecting = self.reconnecting != nil;
    self.reconnecting = nil; self.busy = NO;
    if (reconnecting) nabi_mobile_access_action_result(3, false);
}
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    BOOL folder = self.folder;
    NSString *reconnecting = self.reconnecting;
    if (self.discoverKind && urls.count) {
        NSURL *url = urls.firstObject;
        BOOL access = [url startAccessingSecurityScopedResource];
        NSNumber *directory = nil;
        NSError *error = nil;
        BOOL known = [url getResourceValue:&directory forKey:NSURLIsDirectoryKey error:&error];
        if (access) [url stopAccessingSecurityScopedResource];
        if (!known || ![directory isKindOfClass:NSNumber.class]) {
            nabi_mobile_import_begin();
            nabi_mobile_photo_error(nabi_document_error(error, 0));
            nabi_mobile_import_finish();
            self.reconnecting = nil; self.busy = NO;
            if (reconnecting) nabi_mobile_access_action_result(3, true);
            return;
        }
        folder = directory.boolValue;
    }
    NSArray<NSURL *> *selection = folder && urls.count ? @[urls.firstObject] : urls;
    if (!selection.count) {
        [self documentPickerWasCancelled:controller];
        return;
    }
    void (^import)(void) = ^{
        nabi_mobile_import_pending();
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            NSString *identifier = nabi_save_source(selection, folder, reconnecting);
            if (reconnecting && !identifier) {
                nabi_mobile_import_begin(); nabi_mobile_photo_error(6); nabi_mobile_import_finish();
            } else if (folder) nabi_import_folder(selection.firstObject, identifier);
            else nabi_import_documents(selection, identifier);
            dispatch_async(dispatch_get_main_queue(), ^{
                self.reconnecting = nil; self.busy = NO;
                if (reconnecting) nabi_mobile_access_action_result(3, true);
            });
        });
    };
    NSDictionary *previous = reconnecting ? nabi_grants()[reconnecting] : nil;
    BOOL same = [previous isKindOfClass:NSDictionary.class] &&
        [previous[@"locations"] isEqual:[selection valueForKey:@"absoluteString"]];
    if (!reconnecting || same) { import(); return; }
    [controller dismissViewControllerAnimated:YES completion:^{
        UIViewController *presenter = nabi_presenter();
        if (!presenter) { [self documentPickerWasCancelled:controller]; return; }
        UIAlertController *confirmation = [UIAlertController alertControllerWithTitle:nabi_text("access-reconnect-title")
            message:nabi_text("access-reconnect-message") preferredStyle:UIAlertControllerStyleAlert];
        [confirmation addAction:[UIAlertAction actionWithTitle:nabi_text("cancel") style:UIAlertActionStyleCancel handler:^(UIAlertAction *action) {
            (void)action; [self documentPickerWasCancelled:controller];
        }]];
        [confirmation addAction:[UIAlertAction actionWithTitle:nabi_text("access-reconnect") style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
            (void)action; import();
        }]];
        [presenter presentViewController:confirmation animated:YES completion:nil];
    }];
}
@end

static NabiDocumentPicker *nabi_document_picker(void) {
    static NabiDocumentPicker *delegate;
    if (!delegate) delegate = [NabiDocumentPicker new];
    return delegate;
}

bool nabi_mobile_reopen(const unsigned short *text, int length) {
    if (length < 8 || length > 64) return false;
    NSString *identifier = [[NSString alloc] initWithCharacters:text length:(NSUInteger)length];
    if (!nabi_valid_source_id(identifier)) return false;
    __block BOOL accepted = NO;
    void (^start)(void) = ^{
        NabiDocumentPicker *delegate = nabi_document_picker();
        if (delegate.busy) return;
        delegate.busy = YES; accepted = YES;
        if (nabi_photos_is_collection(identifier)) {
            nabi_photos_open(identifier, ^{
                dispatch_async(dispatch_get_main_queue(), ^{ delegate.busy = NO; });
            });
            return;
        }
        nabi_mobile_import_pending();
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            @autoreleasepool {
                NSMutableDictionary *grants = nabi_grants();
                NSDictionary *record = grants[identifier];
                NSArray *bookmarks = [record isKindOfClass:NSDictionary.class] ? record[@"bookmarks"] : nil;
                NSMutableArray<NSURL *> *urls = [NSMutableArray new];
                NSMutableArray *refreshed = [NSMutableArray new];
                if ([bookmarks isKindOfClass:NSArray.class] && bookmarks.count <= 128) {
                    for (id bookmark in bookmarks) {
                        if (![bookmark isKindOfClass:NSData.class]) break;
                        BOOL stale = NO;
                        NSURL *url = [NSURL URLByResolvingBookmarkData:bookmark options:NSURLBookmarkResolutionWithoutUI
                            relativeToURL:nil bookmarkDataIsStale:&stale error:nil];
                        if (!url) break;
                        NSData *replacement = bookmark;
                        if (stale) {
                            BOOL access = [url startAccessingSecurityScopedResource];
                            replacement = [url bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
                                includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
                            if (access) [url stopAccessingSecurityScopedResource];
                        }
                        if (!replacement) break;
                        [urls addObject:url]; [refreshed addObject:replacement];
                    }
                }
                if (urls.count && urls.count == bookmarks.count) {
                    NSMutableDictionary *updated = [record mutableCopy];
                    updated[@"bookmarks"] = refreshed;
                    updated[@"locations"] = [urls valueForKey:@"absoluteString"];
                    grants[identifier] = updated;
                    nabi_write_grants(grants);
                    if ([record[@"folder"] boolValue]) nabi_import_folder(urls.firstObject, identifier);
                    else nabi_import_documents(urls, identifier);
                } else {
                    nabi_mobile_import_begin();
                    nabi_mobile_photo_error(6);
                    nabi_mobile_import_finish();
                }
                dispatch_async(dispatch_get_main_queue(), ^{ delegate.busy = NO; });
            }
        });
    };
    if (NSThread.isMainThread) start(); else dispatch_sync(dispatch_get_main_queue(), start);
    return accepted;
}

static BOOL nabi_pick_documents(BOOL folder, NSString *reconnecting, BOOL discoverKind) {
    __block BOOL accepted = NO;
    void (^start)(void) = ^{
        NabiDocumentPicker *delegate = nabi_document_picker();
        if (delegate.busy) return;
        UIViewController *presenter = nabi_presenter();
        if (!presenter) return;
        NSArray<UTType *> *types = discoverKind ? @[UTTypeFolder, UTTypeImage, UTTypeData]
            : folder ? @[UTTypeFolder] : @[UTTypeImage, UTTypeData];
        UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
            initForOpeningContentTypes:types asCopy:NO];
        picker.allowsMultipleSelection = !folder && !discoverKind;
        picker.delegate = delegate;
        delegate.folder = folder;
        delegate.discoverKind = discoverKind;
        delegate.reconnecting = reconnecting;
        delegate.busy = YES;
        accepted = YES;
        [presenter presentViewController:picker animated:YES completion:nil];
    };
    if (NSThread.isMainThread) start(); else dispatch_sync(dispatch_get_main_queue(), start);
    return accepted;
}

void nabi_mobile_pick(void) { nabi_pick_documents(NO, nil, NO); }
void nabi_mobile_pick_folder(void) { nabi_pick_documents(YES, nil, NO); }

bool nabi_mobile_reselect(const unsigned short *text, int length) {
    if (length < 8 || length > 64) return false;
    NSString *identifier = [[NSString alloc] initWithCharacters:text length:(NSUInteger)length];
    if (!nabi_valid_source_id(identifier) || nabi_photos_is_collection(identifier)) return false;
    NSDictionary *record = nabi_grants()[identifier];
    if (![record isKindOfClass:NSDictionary.class] || ![record[@"folder"] isKindOfClass:NSNumber.class]) {
        NSString *path = [[NSString stringWithUTF8String:nabi_mobile_path(0)]
            stringByAppendingPathComponent:[NSString stringWithFormat:@"document-sources/%@/.nabi-document-source.json", identifier]];
        NSData *data = [NSData dataWithContentsOfFile:path options:NSDataReadingMappedIfSafe error:nil];
        id marker = data.length <= 1024 * 1024 ? [NSJSONSerialization JSONObjectWithData:data ?: [NSData data] options:0 error:nil] : nil;
        record = [marker isKindOfClass:NSDictionary.class] && [marker[@"id"] isEqual:identifier] ? marker : nil;
    }
    BOOL discoverKind = ![record[@"folder"] isKindOfClass:NSNumber.class];
    return nabi_pick_documents([record[@"folder"] boolValue], identifier, discoverKind);
}

bool nabi_mobile_open_settings(void) {
    __block BOOL accepted = NO;
    void (^start)(void) = ^{
        NSURL *url = [NSURL URLWithString:UIApplicationOpenSettingsURLString];
        NabiDocumentPicker *delegate = nabi_document_picker();
        if (!url || delegate.busy) return;
        delegate.busy = YES; accepted = YES;
        [UIApplication.sharedApplication openURL:url options:@{} completionHandler:^(BOOL success) {
            dispatch_async(dispatch_get_main_queue(), ^{
                delegate.busy = NO;
                nabi_mobile_access_action_result(1, success);
            });
        }];
    };
    if (NSThread.isMainThread) start(); else dispatch_sync(dispatch_get_main_queue(), start);
    return accepted;
}

bool nabi_mobile_manage_photos(void) {
    __block BOOL accepted = NO;
    void (^start)(void) = ^{
        NabiDocumentPicker *delegate = nabi_document_picker();
        UIViewController *presenter = nabi_presenter();
        if (delegate.busy || !presenter || nabi_mobile_photo_status() != 4) return;
        delegate.busy = YES; accepted = YES;
        [PHPhotoLibrary.sharedPhotoLibrary presentLimitedLibraryPickerFromViewController:presenter completionHandler:^(NSArray<NSString *> *identifiers) {
            (void)identifiers;
            dispatch_async(dispatch_get_main_queue(), ^{
                delegate.busy = NO;
                nabi_mobile_access_action_result(2, true);
                nabi_mobile_access_changed();
            });
        }];
    };
    if (NSThread.isMainThread) start(); else dispatch_sync(dispatch_get_main_queue(), start);
    return accepted;
}

bool nabi_mobile_request_photo_access(void) {
    __block BOOL accepted = NO;
    void (^start)(void) = ^{
        NabiDocumentPicker *delegate = nabi_document_picker();
        if (delegate.busy || nabi_mobile_photo_status() != 0) return;
        delegate.busy = YES; accepted = YES;
        [PHPhotoLibrary requestAuthorizationForAccessLevel:PHAccessLevelReadWrite handler:^(PHAuthorizationStatus status) {
            (void)status;
            dispatch_async(dispatch_get_main_queue(), ^{
                delegate.busy = NO;
                nabi_mobile_access_action_result(4, true);
                nabi_mobile_access_changed();
            });
        }];
    };
    if (NSThread.isMainThread) start(); else dispatch_sync(dispatch_get_main_queue(), start);
    return accepted;
}

@interface NabiSettingsPicker : NSObject <UIDocumentPickerDelegate>
@property(nonatomic) BOOL exporting;
@end

@implementation NabiSettingsPicker
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller { (void)controller; }
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    (void)controller;
    if (self.exporting) return;
    NSURL *url = urls.firstObject;
    if (!url) return;
    nabi_mobile_settings_import(open(url.fileSystemRepresentation, O_RDONLY | O_CLOEXEC));
}
@end

static void nabi_present_settings_picker(UIDocumentPickerViewController *picker, BOOL exporting) {
    static NabiSettingsPicker *delegate;
    if (!delegate) delegate = [NabiSettingsPicker new];
    UIViewController *presenter = nabi_presenter();
    if (!presenter) {
        if (exporting) nabi_mobile_export_result(false);
        return;
    }
    delegate.exporting = exporting;
    picker.delegate = delegate;
    [presenter presentViewController:picker animated:YES completion:nil];
}

void nabi_mobile_export_settings(const unsigned short *text, int length) {
    if (length < 0) return;
    NSString *path = [[NSString alloc] initWithCharacters:text length:(NSUInteger)length];
    dispatch_async(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
            initForExportingURLs:@[[NSURL fileURLWithPath:path]] asCopy:YES];
        nabi_present_settings_picker(picker, YES);
    });
}

void nabi_mobile_import_settings(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
            initForOpeningContentTypes:@[UTTypeJSON, UTTypeData] asCopy:YES];
        nabi_present_settings_picker(picker, NO);
    });
}

int nabi_decode_image(const char *path, unsigned char **pixels, unsigned int *width, unsigned int *height) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!source) return -1;
        NSDictionary *properties = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        uint64_t w = [properties[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedLongLongValue];
        uint64_t h = [properties[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedLongLongValue];
        if (!w || !h || w > 32768 || h > 32768 || w * h > 64000000) { CFRelease(source); return -2; }
        CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
        CFRelease(source);
        if (!image) return -3;
        unsigned char *data = calloc(w * h, 4);
        CGColorSpaceRef color = CGColorSpaceCreateDeviceRGB();
        CGContextRef context = data ? CGBitmapContextCreate(data, w, h, 8, w * 4, color, kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big) : NULL;
        CGColorSpaceRelease(color);
        if (!context) { free(data); CGImageRelease(image); return -4; }
        CGContextDrawImage(context, CGRectMake(0, 0, w, h), image);
        CGContextRelease(context); CGImageRelease(image);
        for (uint64_t i = 0; i < w * h; ++i) {
            unsigned a = data[i * 4 + 3];
            if (a && a < 255) for (int c = 0; c < 3; ++c) data[i * 4 + c] = MIN(255, (data[i * 4 + c] * 255 + a / 2) / a);
        }
        *pixels = data; *width = (unsigned)w; *height = (unsigned)h;
        return 0;
    }
}
void nabi_free_image(unsigned char *pixels) { free(pixels); }
typedef unsigned char *(*nabi_scaled_alloc)(void *, size_t);
int nabi_decode_image_scaled(const char *path, unsigned int max_side, unsigned long long max_pixels,
        nabi_scaled_alloc alloc, void *context, unsigned int *width, unsigned int *height,
        unsigned int *original) {
    @autoreleasepool {
        if (!max_side || !max_pixels) return -1;
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        NSDictionary *sourceOptions = @{(__bridge NSString *)kCGImageSourceShouldCache: @NO};
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url,
            (__bridge CFDictionaryRef)sourceOptions);
        if (!source) return -1;
        NSDictionary *properties = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        uint64_t w = [properties[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedLongLongValue];
        uint64_t h = [properties[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedLongLongValue];
        NSInteger orientation = [properties[(__bridge NSString *)kCGImagePropertyOrientation] integerValue];
        if (!w || !h || w * h > 256000000ULL) { CFRelease(source); return -2; }
        double scale = MIN(1.0, MIN((double)max_side / (double)MAX(w, h),
            sqrt((double)max_pixels / ((double)w * (double)h))));
        NSUInteger edge = MAX((NSUInteger)1, (NSUInteger)floor((double)MAX(w, h) * scale));
        NSDictionary *options = @{
            (__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways: @YES,
            (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform: @YES,
            (__bridge NSString *)kCGImageSourceShouldCacheImmediately: @YES,
            (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize: @(edge),
        };
        CGImageRef image = CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options);
        CFRelease(source);
        if (!image) return -3;
        size_t ow = CGImageGetWidth(image), oh = CGImageGetHeight(image);
        unsigned char *data = ow && oh && ow <= max_side && oh <= max_side ? alloc(context, ow * oh * 4) : NULL;
        if (!data) { CGImageRelease(image); return -4; }
        CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef bitmap = CGBitmapContextCreate(data, ow, oh, 8, ow * 4, color,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(color);
        if (!bitmap) { CGImageRelease(image); return -4; }
        CGContextSetBlendMode(bitmap, kCGBlendModeCopy);
        CGContextDrawImage(bitmap, CGRectMake(0, 0, ow, oh), image);
        CGContextRelease(bitmap); CGImageRelease(image);
        for (size_t i = 0; i < ow * oh; ++i) {
            unsigned a = data[i * 4 + 3];
            if (a && a < 255) for (int c = 0; c < 3; ++c) data[i * 4 + c] = MIN(255, (data[i * 4 + c] * 255 + a / 2) / a);
        }
        BOOL swapped = orientation >= 5 && orientation <= 8;
        *width = (unsigned int)ow; *height = (unsigned int)oh;
        original[0] = (unsigned int)(swapped ? h : w); original[1] = (unsigned int)(swapped ? w : h);
        return 0;
    }
}

void nabi_mobile_copy_text(const unsigned short *text, int length) {
    if (length < 0) return;
    NSString *value = [[NSString alloc] initWithCharacters:text length:(NSUInteger)length];
    dispatch_async(dispatch_get_main_queue(), ^{ UIPasteboard.generalPasteboard.string = value; });
}

extern void nabi_output_selection(const unsigned short *, size_t);

static NSURL *nabi_output_source(NSString *identifier) {
    if (!nabi_valid_source_id(identifier)) return nil;
    NSDictionary *record = nabi_grants()[identifier];
    if (![record[@"folder"] boolValue]) return nil;
    NSData *bookmark = [record[@"bookmarks"] firstObject];
    if (!bookmark) return nil;
    return [NSURL URLByResolvingBookmarkData:bookmark options:NSURLBookmarkResolutionWithoutUI
        relativeToURL:nil bookmarkDataIsStale:NULL error:NULL];
}

static BOOL nabi_contains_source(NSURL *folder, NSString *source) {
    if (!source.length) return NO;
    NSDictionary *record = nabi_grants()[source];
    for (NSData *bookmark in record[@"bookmarks"]) {
        NSURL *url = [NSURL URLByResolvingBookmarkData:bookmark options:NSURLBookmarkResolutionWithoutUI
            relativeToURL:nil bookmarkDataIsStale:NULL error:nil];
        NSURL *parent = [record[@"folder"] boolValue] ? url : url.URLByDeletingLastPathComponent;
        if ([parent.URLByStandardizingPath.path isEqualToString:folder.URLByStandardizingPath.path]) return YES;
    }
    return NO;
}

static void nabi_output_directory(NSURL *folder, NSString *knownID, NSString *inputID) {
    if (!folder) { nabi_output_selection(NULL, 0); return; }
    BOOL access = [folder startAccessingSecurityScopedResource];
    NSNumber *writable = nil;
    [folder getResourceValue:&writable forKey:NSURLIsWritableKey error:NULL];
    NSData *bookmark = [folder bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
        includingResourceValuesForKeys:nil relativeToURL:nil error:NULL];
    NSArray *names = [NSFileManager.defaultManager contentsOfDirectoryAtPath:folder.path error:NULL];
    if (access) [folder stopAccessingSecurityScopedResource];
    if (!bookmark || !names || (writable && !writable.boolValue)) { nabi_output_selection(NULL, 0); return; }
    NSString *sourceID = knownID ?: nabi_save_source(@[folder], YES, nil);
    if (!sourceID) { nabi_output_selection(NULL, 0); return; }
    NSDictionary *selection = @{@"id":sourceID, @"same_source":@(nabi_contains_source(folder, inputID)), @"token":[bookmark base64EncodedStringWithOptions:0],
        @"label":folder.lastPathComponent, @"display_path":folder.path, @"names":names};
    NSData *data = [NSJSONSerialization dataWithJSONObject:selection options:0 error:NULL];
    NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    NSData *utf16 = [json dataUsingEncoding:NSUTF16LittleEndianStringEncoding];
    nabi_output_selection(utf16.bytes, utf16.length / 2);
}

@interface NabiOutputPicker : NSObject <UIDocumentPickerDelegate>
@property(nonatomic, copy) NSString *inputID;
@end
@implementation NabiOutputPicker
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)picker {
    nabi_output_selection(NULL, 0);
}
- (void)documentPicker:(UIDocumentPickerViewController *)picker didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        nabi_output_directory(urls.firstObject, nil, self.inputID);
    });
}
@end

bool nabi_pick_output_folder(const unsigned char *source, size_t length, bool prompt, __unused bool rememberWrite) {
    NSString *identifier = [[NSString alloc] initWithBytes:source length:length encoding:NSUTF8StringEncoding];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSURL *initial = nabi_output_source(identifier);
        if (!prompt) { nabi_output_directory(initial, identifier, nil); return; }
        dispatch_async(dispatch_get_main_queue(), ^{
            static NabiOutputPicker *delegate;
            if (!delegate) delegate = [NabiOutputPicker new];
            delegate.inputID = identifier;
            UIViewController *presenter = nabi_presenter();
            if (!presenter || presenter.presentedViewController) { nabi_output_selection(NULL, 0); return; }
            UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
                initForOpeningContentTypes:@[UTTypeFolder] asCopy:NO];
            picker.delegate = delegate;
            if (initial) picker.directoryURL = initial;
            [presenter presentViewController:picker animated:YES completion:nil];
        });
    });
    return true;
}
int nabi_store_output_json(const unsigned short *text,int length) {
    @autoreleasepool {
        NSString *json=[[NSString alloc] initWithCharacters:text length:length];
        NSArray *args=[NSJSONSerialization JSONObjectWithData:[json dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
        if (args.count!=4) return -1;
        NSURL *folder = nil;
        if ([args[0] isEqualToString:@"downloads"]) {
            NSURL *documents = [[NSFileManager.defaultManager URLsForDirectory:NSDocumentDirectory inDomains:NSUserDomainMask] firstObject];
            folder = [documents URLByAppendingPathComponent:@"Downloads" isDirectory:YES];
            if (!folder || ![NSFileManager.defaultManager createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:NULL]) return -1;
        } else {
            NSData *bookmark = [[NSData alloc] initWithBase64EncodedString:args[0] options:0];
            folder = [NSURL URLByResolvingBookmarkData:bookmark options:0 relativeToURL:nil bookmarkDataIsStale:NULL error:NULL];
        }
        if (!folder) return -1;
        BOOL access=[folder startAccessingSecurityScopedResource];
        NSURL *url=[folder URLByAppendingPathComponent:args[2] isDirectory:NO];
        NSFileCoordinator *coordinator=[[NSFileCoordinator alloc] initWithFilePresenter:nil];
        __block int result=-1;
        [coordinator coordinateWritingItemAtURL:url options:0 error:NULL byAccessor:^(NSURL *out) {
            NSError *error=nil;
            if ([[NSFileManager defaultManager] copyItemAtURL:[NSURL fileURLWithPath:args[1]] toURL:out error:&error]) result=0;
            else if ([error.domain isEqualToString:NSCocoaErrorDomain] && error.code==NSFileWriteFileExistsError) result=1;
        }];
        if (access) [folder stopAccessingSecurityScopedResource];
        return result;
    }
}

void nabi_delete_originals(const uint8_t *json, size_t length, int *results, size_t count) {
    @autoreleasepool {
        NSArray *args = [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:length]
            options:0 error:nil];
        if (args.count != 3) return;
        NSString *source = args[0];
        BOOL folderSource = [args[1] boolValue];
        NSArray<NSString *> *tokens = args[2];
        if (tokens.count != count || !count) return;
        if (nabi_photos_is_collection(source)) {
            int auth = nabi_mobile_photo_status();
            int result = 2;
            if (auth == 3 || auth == 4) {
                PHFetchResult<PHAsset *> *assets = [PHAsset fetchAssetsWithLocalIdentifiers:tokens options:nil];
                BOOL allowed = assets.count == count;
                for (PHAsset *asset in assets) {
                    if (asset.mediaType != PHAssetMediaTypeImage || ![asset canPerformEditOperation:PHAssetEditOperationDelete]) allowed = NO;
                }
                if (allowed) {
                    NSError *error = nil;
                    BOOL deleted = [PHPhotoLibrary.sharedPhotoLibrary performChangesAndWait:^{
                        [PHAssetChangeRequest deleteAssets:assets];
                    } error:&error];
                    result = deleted ? 0 : (error.code == PHPhotosErrorUserCancelled ? 1 : 3);
                }
            }
            for (size_t i = 0; i < count; ++i) results[i] = result;
            return;
        }
        NSURL *folder = folderSource ? nabi_output_source(source) : nil;
        BOOL scoped = [folder startAccessingSecurityScopedResource];
        for (size_t i = 0; i < count; ++i) {
            NSString *encoded = tokens[i];
            NSRange separator = [encoded rangeOfString:@"/"];
            if (separator.location == NSNotFound) continue;
            NSString *identity = [encoded substringToIndex:separator.location];
            NSString *token = [encoded substringFromIndex:NSMaxRange(separator)];
            if (!token.length) continue;
            NSURL *item = nil;
            if (folderSource) {
                if (!folder || ![token.lastPathComponent isEqual:token] || [@[@".", @".."] containsObject:token]) continue;
                item = [folder URLByAppendingPathComponent:token isDirectory:NO];
            } else {
                NSData *bookmark = [[NSData alloc] initWithBase64EncodedString:token options:0];
                if (!bookmark) continue;
                item = [NSURL URLByResolvingBookmarkData:bookmark options:NSURLBookmarkResolutionWithoutUI
                    relativeToURL:nil bookmarkDataIsStale:NULL error:nil];
            }
            if (!item.isFileURL) continue;
            BOOL itemScoped = !folderSource && [item startAccessingSecurityScopedResource];
            NSFileCoordinator *coordinator = [[NSFileCoordinator alloc] initWithFilePresenter:nil];
            [coordinator coordinateWritingItemAtURL:item options:NSFileCoordinatorWritingForDeleting error:nil byAccessor:^(NSURL *original) {
                if (![identity isEqualToString:nabi_file_identity(original)]) return;
                if ([NSFileManager.defaultManager trashItemAtURL:original resultingItemURL:NULL error:nil]) results[i] = 0;
            }];
            if (itemScoped) [item stopAccessingSecurityScopedResource];
        }
        if (scoped) [folder stopAccessingSecurityScopedResource];
    }
}
