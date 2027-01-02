#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

// All buffers exchanged with Rust are packed RGBA in sRGB. The canvas uses
// premultiplied alpha, while photos use straight alpha.
static CGContextRef bitmap(void *rgba, size_t w, size_t h) {
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(rgba, w, h, 8, w * 4, space,
        kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    return ctx;
}

static bool drawPhoto(CGImageRef image, uint8_t *out, size_t w, size_t h) {
    if (!image || CGImageGetWidth(image) != w || CGImageGetHeight(image) != h) return false;
    CGContextRef ctx = bitmap(out, w, h);
    if (!ctx) return false;
    CGContextSetBlendMode(ctx, kCGBlendModeCopy);
    CGContextDrawImage(ctx, CGRectMake(0, 0, w, h), image);
    CGContextRelease(ctx);
    for (size_t i = 0; i < w*h*4; i += 4) {
        unsigned alpha = out[i+3];
        if (alpha == 0 || alpha == 255) continue;
        for (int c = 0; c < 3; c++)
            out[i+c] = MIN(255u, (out[i+c]*255u + alpha/2)/alpha);
    }
    return true;
}

// Called only in response to a capture command, on the main thread.
bool rp_authorize(void) {
    if (CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess()) return true;
    dispatch_async(dispatch_get_main_queue(), ^{
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"需要录屏权限才能截取其他应用窗口";
        alert.informativeText = @"请在「隐私与安全性」的录屏设置中允许 RongPin，然后退出并重新打开应用。若已开启，请检查授权的是当前安装的版本。";
        [alert addButtonWithTitle:@"打开系统设置"];
        [alert addButtonWithTitle:@"取消"];
        [NSApp activateIgnoringOtherApps:YES];
        if ([alert runModal] == NSAlertFirstButtonReturn)
            [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"]];
    });
    return false;
}

// Each capture worker keeps its own display filter for repeated recording frames.
// The callbacks only own Objective-C objects; a late result cannot touch Rust memory.
static SCContentFilter *displayFilter(CGDirectDisplayID display) API_AVAILABLE(macos(14.0)) {
    NSMutableDictionary *cache = NSThread.currentThread.threadDictionary;
    NSString *key = [NSString stringWithFormat:@"RongPin.filter.%u", display];
    if (cache[key]) return cache[key];
    dispatch_semaphore_t ready = dispatch_semaphore_create(0);
    __block SCContentFilter *filter = nil;
    [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:YES
        completionHandler:^(SCShareableContent *content, NSError *error) {
        if (!error) {
            NSMutableArray *exclude = [NSMutableArray array];
            for (SCWindow *win in content.windows) {
                if (win.owningApplication.processID == NSProcessInfo.processInfo.processIdentifier &&
                    [win.title isEqualToString:@"RongPin · 捕获"]) [exclude addObject:win];
            }
            for (SCDisplay *screen in content.displays) {
                if (screen.displayID != display) continue;
                filter = [[SCContentFilter alloc] initWithDisplay:screen excludingWindows:exclude];
                break;
            }
        }
        dispatch_semaphore_signal(ready);
    }];
    if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 5*NSEC_PER_SEC))) return nil;
    if (filter) cache[key] = filter;
    return filter;
}

int rp_grab(uint32_t display, uint32_t x, uint32_t y, uint32_t w, uint32_t h,
            uint32_t pixelsWide, uint32_t pixelsHigh, uint8_t *out) {
    @autoreleasepool {
        if (!CGPreflightScreenCaptureAccess()) return -1;
        if (@available(macOS 14.0, *)) {
            SCContentFilter *filter = displayFilter(display);
            if (!filter) return -2;
            SCStreamConfiguration *cfg = [SCStreamConfiguration new];
            cfg.sourceRect = CGRectMake(x, y, w, h);
            cfg.width = pixelsWide;
            cfg.height = pixelsHigh;
            cfg.showsCursor = NO;
            cfg.colorSpaceName = kCGColorSpaceSRGB;
            dispatch_semaphore_t ready = dispatch_semaphore_create(0);
            __block id snapshot = nil;
            [SCScreenshotManager captureImageWithFilter:filter configuration:cfg
                completionHandler:^(CGImageRef image, NSError *error) {
                if (!error && image) snapshot = (__bridge id)image;
                dispatch_semaphore_signal(ready);
            }];
            if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 5*NSEC_PER_SEC))) return -3;
            return drawPhoto((__bridge CGImageRef)snapshot, out, pixelsWide, pixelsHigh) ? 1 : -4;
        }
        return 0; // macOS 13: use the existing Quartz capture path.
    }
}

// Quartz on macOS 13 returns the display's RGB samples without carrying the
// profile through the screenshots crate. Convert them before editing.
bool rp_legacy_color(uint32_t display, const uint8_t *src, uint8_t *out, size_t w, size_t h) {
    CGColorSpaceRef space = CGDisplayCopyColorSpace(display);
    if (!space) return false;
    CGDataProviderRef data = CGDataProviderCreateWithData(NULL, src, w*h*4, NULL);
    CGImageRef img = CGImageCreate(w, h, 8, 32, w*4, space,
        kCGBitmapByteOrder32Big | kCGImageAlphaNoneSkipLast, data, NULL, false, kCGRenderingIntentDefault);
    bool ok = drawPhoto(img, out, w, h);
    if (img) CGImageRelease(img);
    CGDataProviderRelease(data);
    CGColorSpaceRelease(space);
    return ok;
}

size_t rp_icc(uint8_t *dest, size_t capacity) {
    @autoreleasepool {
        NSData *profile = NSColorSpace.sRGBColorSpace.ICCProfileData;
        if (dest && profile.length <= capacity) [profile getBytes:dest length:profile.length];
        return profile.length;
    }
}

bool rp_copy_png(const uint8_t *bytes, size_t n) {
    @autoreleasepool {
        NSPasteboard *pb = NSPasteboard.generalPasteboard;
        NSData *png = [NSData dataWithBytes:bytes length:n];
        NSPasteboardItem *item = [NSPasteboardItem new];
        if (![item setData:png forType:NSPasteboardTypePNG]) return false;
        [pb clearContents];
        return [pb writeObjects:@[item]];
    }
}

// Load through ImageIO so embedded profiles are applied before RGBA extraction.
typedef uint8_t *(*AllocateImage)(void *, uint32_t, uint32_t);
bool rp_read_photo(const char *path, void *owner, AllocateImage allocate) {
    @autoreleasepool {
        CGImageSourceRef source = NULL;
        if (path) {
            NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
            source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
        } else {
            NSPasteboard *pb = NSPasteboard.generalPasteboard;
            NSString *type = [pb availableTypeFromArray:@[NSPasteboardTypePNG, NSPasteboardTypeTIFF]];
            NSData *bytes = type ? [pb dataForType:type] : nil;
            if (bytes) source = CGImageSourceCreateWithData((__bridge CFDataRef)bytes, NULL);
        }
        if (!source) return false;
        NSDictionary *info = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
        size_t w = [info[(__bridge NSString *)kCGImagePropertyPixelWidth] unsignedIntegerValue];
        size_t h = [info[(__bridge NSString *)kCGImagePropertyPixelHeight] unsignedIntegerValue];
        bool ok = false;
        if (w && h && w <= 32000 && h <= 32000 && w*h <= 50000000) {
            CGImageRef img = CGImageSourceCreateImageAtIndex(source, 0, NULL);
            if (img) {
                uint8_t *out = allocate(owner, (uint32_t)w, (uint32_t)h);
                ok = out && drawPhoto(img, out, w, h);
                CGImageRelease(img);
            }
        }
        CFRelease(source);
        return ok;
    }
}

// Core Text shapes the entire run, including variation selectors and ZWJ emoji.
double rp_text(const uint8_t *utf8, size_t len, double size, uint32_t color,
               uint8_t *rgba, size_t w, size_t h, double x, double y) {
    @autoreleasepool {
        NSString *s = [[NSString alloc] initWithBytes:utf8 length:len encoding:NSUTF8StringEncoding];
        if (!s.length) return 0;
        NSColor *ink = [NSColor colorWithSRGBRed:((color >> 16) & 255)/255.0
                                            green:((color >> 8) & 255)/255.0
                                             blue:(color & 255)/255.0 alpha:1];
        NSDictionary *attrs = @{NSFontAttributeName: [NSFont systemFontOfSize:size],
            (__bridge NSString *)kCTForegroundColorAttributeName: (__bridge id)ink.CGColor};
        NSAttributedString *run = [[NSAttributedString alloc] initWithString:s attributes:attrs];
        CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)run);
        CGFloat ascent = 0, descent = 0;
        double width = CTLineGetTypographicBounds(line, &ascent, &descent, NULL);
        if (rgba) {
            CGContextRef ctx = bitmap(rgba, w, h);
            if (ctx) {
                CGContextSetTextPosition(ctx, round(x), round(h - y - (ascent-descent)/2));
                CTLineDraw(line, ctx);
                CGContextRelease(ctx);
            }
        }
        CFRelease(line);
        return width;
    }
}

// Nil targets let the active filename field handle standard editing commands.
void rp_edit_menu(void) {
    NSMenu *edit = [[NSMenu alloc] initWithTitle:@"编辑"];
    [edit addItemWithTitle:@"撤销" action:@selector(undo:) keyEquivalent:@"z"];
    NSMenuItem *redo = [edit addItemWithTitle:@"重做" action:@selector(redo:) keyEquivalent:@"z"];
    redo.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
    [edit addItem:NSMenuItem.separatorItem];
    [edit addItemWithTitle:@"剪切" action:@selector(cut:) keyEquivalent:@"x"];
    [edit addItemWithTitle:@"复制" action:@selector(copy:) keyEquivalent:@"c"];
    [edit addItemWithTitle:@"粘贴" action:@selector(paste:) keyEquivalent:@"v"];
    [edit addItemWithTitle:@"全选" action:@selector(selectAll:) keyEquivalent:@"a"];
    NSMenuItem *item = [NSApp.mainMenu addItemWithTitle:@"编辑" action:NULL keyEquivalent:@""];
    item.submenu = edit;
    // Accessory apps have no visible application menu. Dispatch editing keys
    // directly to a focused AppKit field, never to our screenshot editor.
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *event) {
        if ((event.modifierFlags & NSEventModifierFlagCommand) &&
            [NSApp.keyWindow.firstResponder isKindOfClass:NSTextView.class] &&
            [edit performKeyEquivalent:event]) return nil;
        return event;
    }];
}

typedef void (*SaveResult)(void *, const char *);
void rp_recording_panel(const char *name, void *token, SaveResult done) {
    NSString *filename = [NSString stringWithUTF8String:name];
    dispatch_async(dispatch_get_main_queue(), ^{
        NSSavePanel *panel = NSSavePanel.savePanel;
        panel.title = @"保存录制";
        panel.nameFieldStringValue = filename;
        UTType *type = [UTType typeWithFilenameExtension:filename.pathExtension];
        if (type) panel.allowedContentTypes = @[type];
        panel.canCreateDirectories = YES;
        [NSApp activateIgnoringOtherApps:YES];
        [panel beginWithCompletionHandler:^(NSModalResponse response) {
            done(token, response == NSModalResponseOK ? panel.URL.fileSystemRepresentation : NULL);
        }];
    });
}
