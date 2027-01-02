#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

// An inline input client lives only while a text annotation is being edited.
// The canvas owns committed text. The input method owns this transient run.
@interface RPComposition : NSView <NSTextInputClient>
@property(nonatomic, copy) NSString *marked;
@property(nonatomic) NSRange selection;
@property(nonatomic) NSPoint anchor; // top-left in content coordinates (points)
@property(nonatomic, strong) NSFont *font;
@property(nonatomic) CGFloat scroll;
@property(nonatomic) BOOL closing;
@end

@implementation RPComposition
- (BOOL)acceptsFirstResponder { return YES; }
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { return nil; }
- (NSInteger)windowLevel { return self.window.level; }
- (BOOL)hasMarkedText { return self.marked.length != 0; }
- (NSRange)markedRange {
    return self.hasMarkedText ? NSMakeRange(0, self.marked.length) : NSMakeRange(NSNotFound, 0);
}
- (NSRange)selectedRange { return self.selection; }
- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText { return @[]; }
- (NSUInteger)characterIndexForPoint:(NSPoint)point { return NSNotFound; }
- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range
                                                actualRange:(NSRangePointer)actual {
    NSRange part = NSIntersectionRange(range, NSMakeRange(0, self.marked.length));
    if (!part.length) return nil;
    if (actual) *actual = part;
    return [[NSAttributedString alloc] initWithString:[self.marked substringWithRange:part]];
}

- (CGFloat)offset:(NSUInteger)index {
    NSString *prefix = [self.marked substringToIndex:MIN(index, self.marked.length)];
    return [prefix sizeWithAttributes:@{NSFontAttributeName:self.font}].width;
}

- (void)positionPreview {
    if (!self.superview) return;
    NSSize bounds = self.superview.bounds.size;
    CGFloat width = MIN(bounds.width, ceil([self offset:self.marked.length]) + 12);
    CGFloat height = ceil(self.font.ascender - self.font.descender) + 8;
    CGFloat x = MIN(MAX(0, self.anchor.x - 6), MAX(0, bounds.width - width));
    CGFloat top = MIN(MAX(0, self.anchor.y - 3), MAX(0, bounds.height - height));
    CGFloat y = self.superview.isFlipped ? top : bounds.height - top - height;
    self.scroll = MAX(0, [self offset:self.selection.location] - width + 12);
    self.frame = NSMakeRect(x, y, width, height);
    self.needsDisplay = YES;
    [self.inputContext invalidateCharacterCoordinates];
}

// AppKit expects a rectangle in global screen points, including on Retina and
// secondary displays. The preview and candidate window use the same anchor.
- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual {
    NSUInteger i = MIN(range.location, self.marked.length);
    if (actual) *actual = NSMakeRange(i, 0);
    CGFloat x = MIN(MAX(1, 6 + [self offset:i] - self.scroll), NSWidth(self.bounds) - 1);
    NSRect caret = NSMakeRect(x, 0, 1, NSHeight(self.bounds));
    return [self.window convertRectToScreen:[self convertRect:caret toView:nil]];
}

- (void)drawRect:(NSRect)dirty {
    if (!self.hasMarkedText) return;
    [[NSColor colorWithWhite:0.10 alpha:0.96] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:self.bounds xRadius:5 yRadius:5] fill];
    CGFloat x = 6 - self.scroll;
    CGFloat caret = x + [self offset:self.selection.location];
    [[NSColor colorWithSRGBRed:0.30 green:0.72 blue:1 alpha:1] setFill];
    if (self.selection.length) {
        CGFloat end = x + [self offset:NSMaxRange(self.selection)];
        NSRectFill(NSMakeRect(caret, 2, end - caret, NSHeight(self.bounds) - 5));
    } else {
        NSRectFill(NSMakeRect(caret, 3, 1, NSHeight(self.bounds) - 7));
    }
    [self.marked drawAtPoint:NSMakePoint(x, 3) withAttributes:@{
        NSFontAttributeName:self.font, NSForegroundColorAttributeName:NSColor.whiteColor,
        NSUnderlineStyleAttributeName:@(NSUnderlineStyleSingle)
    }];
}

- (void)setMarkedText:(id)value selectedRange:(NSRange)selection replacementRange:(NSRange)range {
    if (self.closing) return;
    NSString *update = [value isKindOfClass:NSAttributedString.class] ? [value string] : value;
    if (range.location <= self.marked.length && range.length <= self.marked.length - range.location) {
        self.marked = [self.marked stringByReplacingCharactersInRange:range withString:update];
    } else {
        self.marked = update;
    }
    NSUInteger start = MIN(selection.location, self.marked.length);
    self.selection = NSMakeRange(start, MIN(selection.length, self.marked.length - start));
    [self positionPreview];
}
- (void)unmarkText {
    self.marked = @"";
    self.selection = NSMakeRange(0, 0);
    [self positionPreview];
}
- (void)insertText:(id)value {
    [self insertText:value replacementRange:NSMakeRange(NSNotFound, 0)];
}
- (void)insertText:(id)value replacementRange:(NSRange)range {
    if (self.closing) return;
    [self unmarkText];
    // Only commits enter Tao's ReceivedImeText queue. Do not send that same
    // keystroke to Tao again, even when Space or a digit picked a candidate.
    [(id<NSTextInputClient>)self.superview insertText:value replacementRange:NSMakeRange(NSNotFound, 0)];
}
- (void)keyDown:(NSEvent *)event {
    if (self.hasMarkedText && event.keyCode == kVK_Escape) {
        [self.inputContext discardMarkedText];
        [self unmarkText];
        return;
    }
    if (!self.hasMarkedText && ((event.modifierFlags & NSEventModifierFlagCommand) ||
        event.keyCode == kVK_Return || event.keyCode == kVK_ANSI_KeypadEnter ||
        event.keyCode == kVK_Delete || event.keyCode == kVK_Escape)) {
        // Outside composition, Return, Backspace and Escape edit the annotation.
        [self.superview keyDown:event];
        return;
    }
    [self interpretKeyEvents:@[event]];
}
- (void)doCommandBySelector:(SEL)selector {
    // A key consumed by the IME must not also edit or finish the annotation.
}
- (void)keyUp:(NSEvent *)event { [self.superview keyUp:event]; }
- (void)flagsChanged:(NSEvent *)event { [self.superview flagsChanged:event]; }
@end

void *rp_ime_open(void *host) {
    NSView *parent = (__bridge NSView *)host;
    RPComposition *input = [[RPComposition alloc] initWithFrame:NSMakeRect(0, 0, 1, 1)];
    input.marked = @"";
    input.font = [NSFont systemFontOfSize:16];
    input.wantsLayer = YES;
    [parent addSubview:input];
    if (![parent.window makeFirstResponder:input]) {
        [input removeFromSuperview];
        return NULL;
    }
    return (__bridge_retained void *)input;
}

void rp_ime_move(void *token, double x, double y, double size) {
    RPComposition *input = (__bridge RPComposition *)token;
    CGFloat scale = input.window.backingScaleFactor;
    if (scale <= 0) return;
    NSPoint anchor = NSMakePoint(x/scale, y/scale);
    CGFloat points = MIN(32, MAX(14, size/scale));
    if (NSEqualPoints(input.anchor, anchor) && input.font.pointSize == points && NSHeight(input.frame) > 1) return;
    input.anchor = anchor;
    input.font = [NSFont systemFontOfSize:points];
    [input positionPreview];
}

void rp_ime_close(void *token) {
    RPComposition *input = (__bridge_transfer RPComposition *)token;
    input.closing = YES;
    if (input.hasMarkedText) [input.inputContext discardMarkedText];
    if (input.window.firstResponder == input) [input.window makeFirstResponder:input.superview];
    [input removeFromSuperview];
}


// Exercise the same input client installed on the mounted application's canvas.
// No keyboard layout, screen capture permission or global keystrokes are needed.
int rp_ime_check(void *token) {
    RPComposition *input = (__bridge RPComposition *)token;
    if (input.window.firstResponder != input || !input.inputContext) return 1;
    NSRange none = NSMakeRange(NSNotFound, 0);
    [input setMarkedText:@"ce" selectedRange:NSMakeRange(2, 0) replacementRange:none];
    CGFloat first = NSWidth(input.frame);
    [input setMarkedText:[[NSAttributedString alloc] initWithString:@"ce shi"]
           selectedRange:NSMakeRange(6, 0) replacementRange:none];
    if (!input.hasMarkedText || input.markedRange.length != 6 ||
        NSWidth(input.frame) <= first || input.selectedRange.location != 6) return 2;
    NSRect candidate = [input firstRectForCharacterRange:input.selectedRange actualRange:NULL];
    if (!NSContainsRect(input.window.frame, candidate)) return 3;
    NSBitmapImageRep *rep = [input bitmapImageRepForCachingDisplayInRect:input.bounds];
    if (!rep) return 4;
    [input cacheDisplayInRect:input.bounds toBitmapImageRep:rep];
    BOOL visible = NO;
    for (NSInteger y = 0; y < rep.pixelsHigh && !visible; y++) {
        for (NSInteger x = 0; x < rep.pixelsWide; x++) {
            NSColor *p = [[rep colorAtX:x y:y] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
            if (p.alphaComponent > 0.7 && p.redComponent > 0.75) {
                visible = YES;
                break;
            }
        }
    }
    if (!visible) return 5;
    NSEvent *escape = [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:0 timestamp:0 windowNumber:input.window.windowNumber context:nil
        characters:@"\033" charactersIgnoringModifiers:@"\033" isARepeat:NO keyCode:kVK_Escape];
    [input keyDown:escape];
    if (input.hasMarkedText) return 6;
    [input setMarkedText:@"ce shi" selectedRange:NSMakeRange(6, 0) replacementRange:none];
    [input insertText:@"测试" replacementRange:none];
    return input.hasMarkedText ? 7 : 0;
}
