#import <AppKit/AppKit.h>

static __weak NSWindow *viewerWindow;
static NSRect trafficLights;
static bool nativeFullscreen;
static const NSWindowButton buttonTypes[] = {
    NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton
};
enum { buttonCount = sizeof(buttonTypes) / sizeof(buttonTypes[0]) };
static NSPoint buttonCenters[buttonCount] = {{14, 14}, {34, 14}, {54, 14}};
static NSButton *fullscreenButtons[buttonCount];

void nabi_attach_window(void *nativeView) {
    NSCAssert(NSThread.isMainThread, @"Window setup must run on the main thread");
    NSView *view = (__bridge NSView *)nativeView;
    viewerWindow = view.window;
    if (!viewerWindow) return;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSString *name in @[NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification]) {
        [center addObserverForName:name object:viewerWindow queue:nil usingBlock:^(NSNotification *event) {
            nativeFullscreen = [event.name isEqualToString:NSWindowDidEnterFullScreenNotification];
            viewerWindow.contentView.needsDisplay = YES;
        }];
    }
}

bool nabi_native_fullscreen(void) {
    return nativeFullscreen || (viewerWindow.styleMask & NSWindowStyleMaskFullScreen);
}

static NSButton *fullscreenButton(NSWindow *window, size_t index);

float nabi_update_traffic_lights(bool visible, float *barHeight) {
    NSCAssert(NSThread.isMainThread, @"Window controls must run on the main thread");
    NSWindow *window = viewerWindow;
    trafficLights = NSZeroRect;
    if (!window) return 0;
    BOOL fullscreen = !(window.styleMask & NSWindowStyleMaskTitled) || nabi_native_fullscreen();
    CGFloat width = NSWidth(window.frame);
    NSRect frames[buttonCount] = {};
    for (size_t i = 0; i < buttonCount; i++) {
        NSButton *button;
        if (fullscreen) {
            if (!visible && !fullscreenButtons[i]) continue;
            button = fullscreenButton(window, i);
        } else {
            [fullscreenButtons[i] removeFromSuperview];
            fullscreenButtons[i] = nil;
            button = [window standardWindowButton:buttonTypes[i]];
        }
        if (!button) continue;
        if (button.hidden == visible) button.hidden = !visible;
        if (visible) {
            frames[i] = [button convertRect:button.bounds toView:nil];
            trafficLights = NSUnionRect(trafficLights, frames[i]);
        }
    }
    if (NSIsEmptyRect(trafficLights)) return 0;
    CGFloat centerY = NSHeight(window.frame) - NSMidY(trafficLights);
    // Ignore transient off-screen positions during full-screen transitions.
    if (!(centerY >= 10 && centerY <= 24)) {
        trafficLights = NSZeroRect;
        return 0;
    }
    BOOL left = NSMidX(trafficLights) < width / 2;
    if (!fullscreen) {
        for (size_t i = 0; i < buttonCount; i++) {
            if (NSIsEmptyRect(frames[i])) continue;
            CGFloat x = NSMidX(frames[i]);
            buttonCenters[i] = NSMakePoint(left ? x : width - x, centerY);
        }
    }
    *barHeight = 2 * centerY;
    return left ? NSMaxX(trafficLights) : NSMinX(trafficLights) - width;
}

bool nabi_over_traffic_lights(void) {
    NSWindow *window = viewerWindow;
    return window && !NSIsEmptyRect(trafficLights) &&
        NSPointInRect(window.mouseLocationOutsideOfEventStream, NSInsetRect(trafficLights, -6, -6));
}

@interface NabiFullscreen : NSObject
@property(nonatomic, weak) NSWindow *window;
@property(nonatomic) NSRect savedFrame;
@property(nonatomic) NSWindowStyleMask savedStyle;
@property(nonatomic) BOOL savedMovable;
@property(nonatomic) NSApplicationPresentationOptions savedPresentation;
@property(nonatomic) BOOL blackout;
@property(nonatomic) BOOL exitRequested;
@property(nonatomic, strong) NSMutableArray<NSWindow *> *shades;
@end

@implementation NabiFullscreen
- (instancetype)init {
    if ((self = [super init])) {
        _shades = [NSMutableArray array];
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        for (NSString *name in @[NSApplicationDidChangeScreenParametersNotification,
                                 NSApplicationDidBecomeActiveNotification,
                                 NSApplicationDidResignActiveNotification,
                                 NSWindowDidMiniaturizeNotification, NSWindowDidDeminiaturizeNotification]) {
            [center addObserver:self selector:@selector(refresh:) name:name object:nil];
        }
        [center addObserver:self selector:@selector(closing:) name:NSWindowWillCloseNotification object:nil];
    }
    return self;
}
- (void)clearShades {
    for (NSWindow *shade in self.shades) [shade orderOut:nil];
    [self.shades removeAllObjects];
}
- (void)refresh:(NSNotification *)notification {
    NSWindow *window = self.window;
    if (!window) return;
    [self clearShades];
    BOOL presenting = NSApp.active && !window.miniaturized;
    NSApp.presentationOptions = presenting
        ? (NSApplicationPresentationAutoHideDock | NSApplicationPresentationAutoHideMenuBar)
        : self.savedPresentation;
    NSScreen *screen = window.screen ?: NSScreen.mainScreen;
    if (!screen) return;
    [window setFrame:screen.frame display:YES];
    if (!self.blackout || !presenting) return;
    for (NSScreen *other in NSScreen.screens) {
        if (other == screen || NSEqualRects(other.frame, screen.frame)) continue;
        NSWindow *shade = [[NSWindow alloc] initWithContentRect:other.frame
            styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        shade.releasedWhenClosed = NO;
        shade.backgroundColor = NSColor.blackColor;
        shade.opaque = YES;
        shade.hasShadow = NO;
        shade.ignoresMouseEvents = YES;
        shade.hidesOnDeactivate = YES;
        shade.level = NSFloatingWindowLevel;
        shade.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces |
            NSWindowCollectionBehaviorStationary | NSWindowCollectionBehaviorIgnoresCycle;
        [shade orderFront:nil];
        [self.shades addObject:shade];
    }
}
- (void)requestExit:(id)sender {
    self.exitRequested = YES;
    self.window.contentView.needsDisplay = YES;
}
- (void)leave {
    NSWindow *window = self.window;
    if (!window) return;
    self.window = nil;
    self.exitRequested = NO;
    [self clearShades];
    NSApp.presentationOptions = self.savedPresentation;
    window.styleMask = self.savedStyle;
    [window makeFirstResponder:window.contentView];
    window.movable = self.savedMovable;
    [window setFrame:self.savedFrame display:YES];
}
- (void)closing:(NSNotification *)notification {
    if (notification.object == self.window) [self leave];
}
@end

static NabiFullscreen *controller;

// Neither the borderless viewer nor AppKit's full-screen Space has a persistent title bar.
static NSButton *fullscreenButton(NSWindow *window, size_t index) {
    if (fullscreenButtons[index]) return fullscreenButtons[index];
    NSWindowButton type = buttonTypes[index];
    BOOL native = nabi_native_fullscreen();
    NSButton *button = [NSWindow standardWindowButton:type
        forStyleMask:native ? window.styleMask : controller.savedStyle];
    if (!button) return nil;
    button.target = window;
    if (type == NSWindowZoomButton) {
        if (native) {
            button.action = @selector(toggleFullScreen:);
        } else {
            button.target = controller;
            button.action = @selector(requestExit:);
        }
    } else if (type == NSWindowMiniaturizeButton) {
        button.action = @selector(miniaturize:);
        button.enabled = !native;
    } else {
        button.action = @selector(performClose:);
    }
    NSView *content = window.contentView;
    BOOL rtl = window.windowTitlebarLayoutDirection == NSUserInterfaceLayoutDirectionRightToLeft;
    NSPoint center = buttonCenters[index];
    if (rtl) center.x = NSWidth(content.bounds) - center.x;
    if (!content.isFlipped) center.y = NSHeight(content.bounds) - center.y;
    button.autoresizingMask = (rtl ? NSViewMinXMargin : NSViewMaxXMargin) |
        (content.isFlipped ? NSViewMaxYMargin : NSViewMinYMargin);
    [button setFrameOrigin:NSMakePoint(center.x - NSWidth(button.frame) / 2,
                                       center.y - NSHeight(button.frame) / 2)];
    [content addSubview:button];
    fullscreenButtons[index] = button;
    return button;
}

void nabi_minimize_window(void) {
    NSCAssert(NSThread.isMainThread, @"Minimize must run on the main thread");
    [viewerWindow miniaturize:nil];
}

bool nabi_set_fullscreen(bool enabled, bool blackout) {
    NSCAssert(NSThread.isMainThread, @"Fullscreen must run on the main thread");
    if (!controller) controller = [NabiFullscreen new];
    if (!enabled || controller.exitRequested) { [controller leave]; return false; }
    if (!controller.window) {
        NSWindow *window = viewerWindow;
        if (!window.screen || nabi_native_fullscreen()) return false;
        controller.window = window;
        controller.savedFrame = window.frame;
        controller.savedStyle = window.styleMask;
        controller.savedMovable = window.movable;
        controller.savedPresentation = NSApp.presentationOptions;
        window.styleMask &= ~(NSWindowStyleMaskTitled | NSWindowStyleMaskFullSizeContentView);
        [window makeFirstResponder:window.contentView];
        window.movable = NO;
    } else if (controller.blackout == blackout) {
        return true;
    }
    controller.blackout = blackout;
    [controller refresh:nil];
    return true;
}
