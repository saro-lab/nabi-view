#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

extern void nabi_enqueue_open_document(const char *path);
extern void nabi_request_close_all(void);
extern void nabi_request_about(void);
extern bool nabi_finished_launching(void);
extern void nabi_stop_open_events(void);
extern void nabi_access_capture_url(NSURL *url);

@interface NabiOpenDocuments : NSObject
@property(nonatomic) BOOL preview;
@property(nonatomic) BOOL running;
- (void)configureMenu;
@end
static NabiOpenDocuments *handler;
static NSString *const viewerOrder = @"NabiViewerFocusOrder";
static NSString *const restoreViewer = @"saro.nabi.view.restoreViewer";
static BOOL shortcutCapture;
static NSMapTable<NSMenuItem *, NSString *> *savedKeys;

static void captureMenu(NSMenu *menu, BOOL capture) {
    for (NSMenuItem *item in menu.itemArray) {
        if (capture && item.keyEquivalent.length) {
            if (![savedKeys objectForKey:item]) [savedKeys setObject:item.keyEquivalent forKey:item];
            item.keyEquivalent = @"";
        }
        if (item.submenu) captureMenu(item.submenu, capture);
    }
}

void nabi_set_shortcut_capture(bool active) {
    shortcutCapture = active;
    if (!savedKeys) savedKeys = [NSMapTable weakToStrongObjectsMapTable];
    if (active) {
        captureMenu(NSApp.mainMenu, YES);
    } else {
        for (NSMenuItem *item in savedKeys.keyEnumerator) item.keyEquivalent = [savedKeys objectForKey:item];
        [savedKeys removeAllObjects];
    }
}

void nabi_configure_menu(void) { [handler configureMenu]; }

void nabi_localize_menu(const char *about, const char *hide, const char *others,
                        const char *show, const char *quit, const char *services) {
    @autoreleasepool {
        for (NSMenuItem *top in NSApp.mainMenu.itemArray) {
            for (NSMenuItem *item in top.submenu.itemArray) {
                const char *title = NULL;
                if (item.action == @selector(showAbout:) || item.action == @selector(orderFrontStandardAboutPanel:)) title = about;
                else if (item.action == @selector(hide:)) title = hide;
                else if (item.action == @selector(hideOtherApplications:)) title = others;
                else if (item.action == @selector(unhideAllApplications:)) title = show;
                else if (item.action == @selector(closeAll:) || item.action == @selector(terminate:)) title = quit;
                else if (item.submenu && item.submenu == NSApp.servicesMenu) title = services;
                if (title) item.title = [NSString stringWithUTF8String:title];
            }
        }
    }
}

@implementation NabiOpenDocuments
- (void)registerHandler:(NSNotification *)notification {
    [[NSAppleEventManager sharedAppleEventManager]
        setEventHandler:self andSelector:@selector(openDocuments:reply:)
        forEventClass:kCoreEventClass andEventID:kAEOpenDocuments];
    [[NSAppleEventManager sharedAppleEventManager]
        setEventHandler:self andSelector:@selector(reopenApplication:reply:)
        forEventClass:kCoreEventClass andEventID:kAEReopenApplication];
}

- (NSArray<NSRunningApplication *> *)recentViewers {
    NSMutableArray *viewers = [NSMutableArray array];
    NSURL *executable = NSRunningApplication.currentApplication.executableURL;
    for (NSNumber *pid in [NSUserDefaults.standardUserDefaults arrayForKey:viewerOrder]) {
        if (![pid isKindOfClass:NSNumber.class]) continue;
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid.intValue];
        if (app && !app.terminated && [app.executableURL isEqual:executable]) [viewers addObject:app];
    }
    return viewers;
}

- (void)rememberViewer:(NSWindow *)window {
    if (!self.running || self.preview || !window.canBecomeMainWindow || [window isKindOfClass:NSPanel.class]) return;
    NSRunningApplication *current = NSRunningApplication.currentApplication;
    NSMutableArray *order = [NSMutableArray arrayWithObject:@(current.processIdentifier)];
    for (NSRunningApplication *app in self.recentViewers) {
        if (![app isEqual:current]) [order addObject:@(app.processIdentifier)];
    }
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    if (![order isEqual:[defaults arrayForKey:viewerOrder]]) [defaults setObject:order forKey:viewerOrder];
}

- (void)windowBecameKey:(NSNotification *)notification {
    [self rememberViewer:notification.object];
}

- (void)restoreWindow:(NSNotification *)notification {
    if (!self.running) return;
    for (NSWindow *window in NSApp.windows) {
        if (!window.canBecomeMainWindow || [window isKindOfClass:NSPanel.class]) continue;
        [NSApp unhide:nil];
        if (window.miniaturized) [window deminiaturize:nil];
        [NSApp.modalWindow ?: window.attachedSheet ?: window makeKeyAndOrderFront:nil];
        break;
    }
}

- (BOOL)activateOtherViewer {
    if (self.preview) return NO;
    NSRunningApplication *app = self.recentViewers.firstObject;
    NSRunningApplication *current = NSRunningApplication.currentApplication;
    if (!app || [app isEqual:current]) return NO;
    if (@available(macOS 14.0, *)) {
        [NSApp yieldActivationToApplication:app];
        [app activateFromApplication:current options:0];
    } else {
        [app activateWithOptions:0];
    }
    if (app.terminated) return NO;
    // Only the owning process can deminiaturize its NSWindow.
    [NSDistributedNotificationCenter.defaultCenter postNotificationName:restoreViewer
        object:@(app.processIdentifier).stringValue userInfo:nil deliverImmediately:YES];
    return YES;
}

- (void)reopenApplication:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    if (self.running && ![self activateOtherViewer]) [self restoreWindow:nil];
}

- (void)didFinishLaunching:(NSNotification *)notification {
    // Finder can supply documents via Apple events even when argv was empty.
    if (nabi_finished_launching() && [notification.userInfo[NSApplicationLaunchIsDefaultLaunchKey] boolValue]
        && [self activateOtherViewer]) {
        [NSApp terminate:nil];
        return;
    }
    self.running = YES;
    [self rememberViewer:NSApp.keyWindow];
    [self configureMenu];
}

- (void)configureMenu {
    for (NSMenuItem *top in NSApp.mainMenu.itemArray) {
        for (NSMenuItem *item in top.submenu.itemArray) {
            if (item.action == @selector(orderFrontStandardAboutPanel:)) {
                item.target = self;
                item.action = @selector(showAbout:);
            } else if (item.action == @selector(terminate:)) {
                item.target = self;
                item.action = @selector(closeAll:);
                item.keyEquivalent = @"";
            }
        }
    }
}

- (void)closeAll:(id)sender { if (!shortcutCapture) nabi_request_close_all(); }
- (void)showAbout:(id)sender { nabi_request_about(); }

- (void)willTerminate:(NSNotification *)notification {
    self.running = NO;
    nabi_stop_open_events();
}

- (void)openDocuments:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    NSAppleEventDescriptor *files = [event paramDescriptorForKeyword:keyDirectObject];
    for (NSInteger index = 1; index <= files.numberOfItems; index++) {
        NSAppleEventDescriptor *entry = [files descriptorAtIndex:index];
        NSURL *url = [entry coerceToDescriptorType:typeFileURL].fileURLValue;
        if (url.isFileURL && url.fileSystemRepresentation != NULL) {
            nabi_access_capture_url(url);
            nabi_enqueue_open_document(url.fileSystemRepresentation);
        }
    }
}
@end

bool nabi_launch_window(const char *bundle, const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:bundle isDirectory:YES relativeToURL:nil];
        NSMutableArray *args = [NSMutableArray arrayWithObject:@"--new-window"];
        if (path) {
            NSString *argument = [[NSFileManager defaultManager] stringWithFileSystemRepresentation:path length:strlen(path)];
            if (!argument) return false;
            [args addObject:argument];
        }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        NSRunningApplication *app = [[NSWorkspace sharedWorkspace]
            launchApplicationAtURL:url
            options:NSWorkspaceLaunchNewInstance | NSWorkspaceLaunchWithoutAddingToRecents
            configuration:@{NSWorkspaceLaunchConfigurationArguments: args}
            error:nil];
#pragma clang diagnostic pop
        return app != nil;
    }
}

void nabi_install_open_documents(bool preview) {
    if (handler != nil) return;
    handler = [NabiOpenDocuments new];
    handler.preview = preview;
    if (!preview) {
        [NSNotificationCenter.defaultCenter addObserver:handler selector:@selector(windowBecameKey:)
            name:NSWindowDidBecomeKeyNotification object:nil];
        [NSDistributedNotificationCenter.defaultCenter addObserver:handler selector:@selector(restoreWindow:)
            name:restoreViewer object:@(NSRunningApplication.currentApplication.processIdentifier).stringValue
            suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
    }
    [[NSNotificationCenter defaultCenter]
        addObserver:handler selector:@selector(registerHandler:)
        name:NSApplicationWillFinishLaunchingNotification object:nil];
    [[NSNotificationCenter defaultCenter]
        addObserver:handler selector:@selector(didFinishLaunching:)
        name:NSApplicationDidFinishLaunchingNotification object:nil];
    [[NSNotificationCenter defaultCenter]
        addObserver:handler selector:@selector(willTerminate:)
        name:NSApplicationWillTerminateNotification object:nil];
}
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
int nabi_default_for_extension(const char *extension) {
    @autoreleasepool {
        UTType *type = [UTType typeWithFilenameExtension:[NSString stringWithUTF8String:extension]];
        if (!type) return -1;
        NSURL *url = [[NSWorkspace sharedWorkspace] URLForApplicationToOpenContentType:type];
        if (!url) return 0;
        return [url.path.stringByStandardizingPath isEqualToString:NSBundle.mainBundle.bundleURL.path.stringByStandardizingPath] ? 1 : 0;
    }
}
int nabi_connect_extension(const char *extension) {
    @autoreleasepool {
        UTType *type = [UTType typeWithFilenameExtension:[NSString stringWithUTF8String:extension]];
        if (!type) return -1;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        __block int result = -1;
        [[NSWorkspace sharedWorkspace] setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL toOpenContentType:type completionHandler:^(NSError *error) { result = error ? -1 : 0; dispatch_semaphore_signal(done); }];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC))) return -1;
        return result;
    }
}
#import <ImageIO/ImageIO.h>
int nabi_decode_image(const char *path, unsigned char **pixels, unsigned int *width, unsigned int *height) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        if (!source) return -1;
        NSDictionary *props = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        NSUInteger w = [props[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedIntegerValue];
        NSUInteger h = [props[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedIntegerValue];
        if (!w || !h || w > 32768 || h > 32768 || w*h > 64000000) { CFRelease(source); return -1; }
        CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
        CFRelease(source);
        if (!image) return -1;
        w = CGImageGetWidth(image); h = CGImageGetHeight(image);
        if (!w || !h || w > 32768 || h > 32768 || w*h > 64000000) { CGImageRelease(image); return -1; }
        unsigned char *data = calloc(w*h, 4);
        CGColorSpaceRef color = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef context = CGBitmapContextCreate(data,w,h,8,w*4,color,kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big);
        CGColorSpaceRelease(color);
        if (!context) { free(data); CGImageRelease(image); return -1; }
        CGContextDrawImage(context,CGRectMake(0,0,w,h),image);
        CGContextRelease(context); CGImageRelease(image);
        for (NSUInteger i=0;i<w*h;i++) { unsigned int a=data[i*4+3]; if(a) for(int c=0;c<3;c++) data[i*4+c]=(unsigned char)MIN(255,(data[i*4+c]*255+a/2)/a); }
        *pixels=data; *width=(unsigned int)w; *height=(unsigned int)h; return 0;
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
