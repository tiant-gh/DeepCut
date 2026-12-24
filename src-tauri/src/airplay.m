// SPDX-License-Identifier: MIT OR Apache-2.0
#import <AVKit/AVKit.h>
#import <AppKit/AppKit.h>

// The web player owns all visible controls. This view anchors only the system
// popover, without covering the original button or opening another window.
@interface DCRoute : NSView <AVRoutePickerViewDelegate>
@property(nonatomic) uint64_t stream;
@property(nonatomic, strong) AVPlayer *player;
@property(nonatomic, strong) AVRoutePickerView *picker;
@property(nonatomic) BOOL presented, pending, handedOff, failed;
@property(nonatomic) double deadline, lastMotion, lastTime, seekDeadline;
@property(nonatomic) float speed;
@property(nonatomic, strong) NSURL *movie;
@property(nonatomic) NSInteger track;
@property(nonatomic) BOOL loadingTrack, missingTrack;
@property(nonatomic) double reconnectUntil;
@end

static DCRoute *route;
static double now(void) { return NSProcessInfo.processInfo.systemUptime; }

@implementation DCRoute
- (NSView *)hitTest:(NSPoint)point { return nil; }
- (void)stop {
    [self.player pause];
    self.player.allowsExternalPlayback = NO;
    self.picker.delegate = nil;
    self.picker.player = nil;
    [self.player replaceCurrentItemWithPlayerItem:nil];
    [self removeFromSuperview];
    if (route == self) route = nil;
}
- (void)routePickerViewWillBeginPresentingRoutes:(AVRoutePickerView *)view {
    self.presented = YES;
}
- (void)routePickerViewDidEndPresentingRoutes:(AVRoutePickerView *)view {
    self.presented = NO;
    self.deadline = now() + 25;
}
// Select on the media item itself: a Mac text overlay isn't sent to the TV.
- (void)selectTrack:(NSInteger)track {
    AVPlayerItem *item = self.player.currentItem;
    self.track = track;
    self.loadingTrack = YES;
    self.missingTrack = NO;
    [item.asset loadMediaSelectionGroupForMediaCharacteristic:AVMediaCharacteristicLegible
        completionHandler:^(AVMediaSelectionGroup *group, NSError *error) {
        (void)error;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (route != self || item != self.player.currentItem || self.track != track) return;
            self.loadingTrack = NO;
            NSArray *choices = group.options;
            AVMediaSelectionOption *option = track > 0 && (NSUInteger)track <= choices.count ? choices[track-1] : nil;
            self.missingTrack = track > 0 && !option;
            if (group) [item selectMediaOption:option inMediaSelectionGroup:group];
        });
    }];
}
- (void)changeMovie:(NSURL *)movie track:(NSInteger)track {
    if ([self.movie isEqual:movie]) {
        if (self.track != track) [self selectTrack:track];
        return;
    }
    // Keep the route, position and actual play/pause state while swapping in
    // another timed-text track. A remux can finish well after the user clicked.
    double time = CMTimeGetSeconds(self.player.currentTime);
    float rate = self.player.rate;
    self.movie = movie;
    [self.player replaceCurrentItemWithPlayerItem:[AVPlayerItem playerItemWithURL:movie]];
    [self selectTrack:track];
    [self seek:isfinite(time) ? time : self.lastTime];
    if (self.handedOff) {
        self.reconnectUntil = now() + 15;
        if (rate > 0) self.player.rate = rate;
    }
}
- (void)showPicker {
    if (self.presented || self.pending) return;
    self.pending = YES;
    self.deadline = now() + 12;
    [self tryPicker];
}
- (void)tryPicker {
    if (route != self || !self.window) return;
    // An inactive app's popover would be dismissed by AppKit immediately.
    // Present it once the same player has regained focus.
    if (!self.window.keyWindow && !NSApp.isActive && !self.handedOff) {
        self.deadline = now() + 12;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_MSEC*400), dispatch_get_main_queue(), ^{
            [self tryPicker];
        });
        return;
    }
    if (self.player.currentItem.status == AVPlayerItemStatusFailed || now() >= self.deadline) {
        self.failed = YES;
        return;
    }
    if (self.loadingTrack || self.player.currentItem.status != AVPlayerItemStatusReadyToPlay) {
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_MSEC*75), dispatch_get_main_queue(), ^{
            [self tryPicker];
        });
        return;
    }
    self.pending = NO;
    // Use AppKit's standard button action. Do not inspect or select any device.
    [self.picker layoutSubtreeIfNeeded];
    for (NSView *view in self.picker.subviews) {
        if ([view isKindOfClass:NSButton.class] && [(NSButton *)view isEnabled]) {
            [(NSButton *)view performClick:nil];
            return;
        }
    }
    self.failed = YES;
}
- (void)seek:(double)value {
    self.lastMotion = now();
    self.lastTime = value;
    self.seekDeadline = self.lastMotion + 3;
    [self.player seekToTime:CMTimeMakeWithSeconds(value, 600)
            toleranceBefore:CMTimeMake(1, 4) toleranceAfter:CMTimeMake(1, 4)];
}
@end

// 0: local, 1: picker/connecting, 2: ready for handoff, 3: playing, 4: paused,
// 5: end, -1: unavailable, -2: playback stopped advancing.
typedef struct { double position; int32_t state; double duration; int32_t missingTrack; } DCStatus;

static DCStatus update(uint64_t stream, const char *file, int action, double value,
                       double x, double y, double volume, double speed, int track) {
    if (action == 0) {
        NSWindow *window = NSApp.mainWindow ?: NSApp.keyWindow;
        // A long conversion can finish while the user is in another app.
        if (!window) {
            for (NSWindow *candidate in NSApp.windows) {
                if (candidate.isVisible && candidate.canBecomeMainWindow) {
                    window = candidate;
                    break;
                }
            }
        }
        if (!window || !file) return (DCStatus){0,-1,0,0};
        NSView *content = window.contentView;
        if (route && (route.stream != stream || route.window != window)) [route stop];
        if (!route) {
            route = [[DCRoute alloc] initWithFrame:NSMakeRect(0,0,38,36)];
            route.stream = stream;
            route.movie = [NSURL fileURLWithPath:[NSString stringWithUTF8String:file]];
            route.player = [AVPlayer playerWithURL:route.movie];
            route.player.appliesMediaSelectionCriteriaAutomatically = NO;
            [route selectTrack:track];
            route.player.allowsExternalPlayback = YES;
            route.speed = speed;
            route.player.volume = volume;
            [route seek:value];
            AVPlayerView *host = [[AVPlayerView alloc] initWithFrame:route.bounds];
            host.player = route.player;
            host.controlsStyle = AVPlayerViewControlsStyleNone;
            [route addSubview:host];
            route.picker = [[AVRoutePickerView alloc] initWithFrame:route.bounds];
            route.picker.routePickerButtonBordered = NO;
            route.picker.player = route.player;
            route.picker.delegate = route;
            [route addSubview:route.picker];
            route.alphaValue = 0.01;
            [content addSubview:route];
        } else {
            [route changeMovie:[NSURL fileURLWithPath:[NSString stringWithUTF8String:file]] track:track];
        }
        [route setFrameOrigin:NSMakePoint(x * content.bounds.size.width - 19,
            (content.isFlipped ? y : 1-y) * content.bounds.size.height - 18)];
        [route showPicker];
    }
    DCRoute *r = route;
    if (!r || r.stream != stream) return (DCStatus){0,0,0,0};
    if (action == 9 && file) [r changeMovie:[NSURL fileURLWithPath:[NSString stringWithUTF8String:file]] track:track];
    AVPlayer *player = r.player;
    double t = CMTimeGetSeconds(player.currentTime);
    if (!isfinite(t)) t = r.lastTime;
    if (action == 8 || r.failed || player.status == AVPlayerStatusFailed ||
        player.currentItem.status == AVPlayerItemStatusFailed || !r.window) {
        [r stop];
        return (DCStatus){t, action == 8 ? 0 : -1,0,0};
    }
    if (!r.handedOff && r.pending) return (DCStatus){t,1,0,0};
    if (r.handedOff && r.reconnectUntil > now() &&
        (!player.externalPlaybackActive || player.currentItem.status != AVPlayerItemStatusReadyToPlay)) {
        if (action == 3) player.rate = r.speed;
        if (action == 4) [player pause];
        if (action == 5) [r seek:value];
        return (DCStatus){r.lastTime,1,0,0};
    }
    r.reconnectUntil = 0;
    if (!player.externalPlaybackActive) {
        if (!r.handedOff && (r.pending || r.presented || now() < r.deadline)) return (DCStatus){t,1,0,0};
        [r stop];
        return (DCStatus){t,0,0,0};
    }
    if (!r.handedOff) {
        if (action != 2) return (DCStatus){t,2,0,0};
        r.handedOff = YES;
        player.volume = volume;
        r.speed = fabs(speed);
        [r seek:value];
        if (speed > 0) player.rate = r.speed;
        t = value;
    }
    switch (action) {
        case 3: r.lastMotion = now(); player.rate = r.speed; break;
        case 4: [player pause]; break;
        case 5: [r seek:value]; t = value; break;
        case 6: player.volume = value; break;
        case 7: r.speed = value; if (player.rate > 0) player.rate = r.speed; break;
    }
    if (now() < r.seekDeadline && fabs(t - r.lastTime) > 1) t = r.lastTime;
    else if (action != 2 && action != 5) r.seekDeadline = 0;
    double duration = CMTimeGetSeconds(player.currentItem.duration);
    if (isfinite(duration) && duration > 0 && t >= duration - 0.2 && player.rate == 0) {
        [r stop];
        return (DCStatus){t,5,0,0};
    }
    if (fabs(t - r.lastTime) > 0.1 || player.rate == 0) {
        r.lastTime = t;
        r.lastMotion = now();
    } else if (now() - r.lastMotion > 30) {
        [r stop];
        return (DCStatus){t,-2,0,0};
    }
    return (DCStatus){t,player.rate > 0 ? 3 : 4,isfinite(duration) ? duration : 0,r.missingTrack};
}

DCStatus deepcut_airplay(uint64_t stream, const char *file, int action, double value,
                         double x, double y, double volume, double speed, int track) {
    @autoreleasepool {
        __block DCStatus result;
        void (^work)(void) = ^{ result = update(stream,file,action,value,x,y,volume,speed,track); };
        if (NSThread.isMainThread) work();
        else dispatch_sync(dispatch_get_main_queue(), work);
        return result;
    }
}

void deepcut_end_airplay(uint64_t stream) {
    dispatch_async(dispatch_get_main_queue(), ^{ if (route.stream == stream) [route stop]; });
}
