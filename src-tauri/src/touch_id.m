// SPDX-License-Identifier: MIT OR Apache-2.0
#import <LocalAuthentication/LocalAuthentication.h>
#import <dispatch/dispatch.h>

// Called on a blocking worker, never the macOS event thread. Each unlock
// gets a fresh policy evaluation. No passcode, watch or prior unlock fallback.
int drift_touch_id(void) {
    @autoreleasepool {
        LAContext *ctx = [LAContext new];
        ctx.localizedFallbackTitle = @"";
        ctx.touchIDAuthenticationAllowableReuseDuration = 0;
        LAPolicy policy = LAPolicyDeviceOwnerAuthenticationWithBiometrics;
        NSError *error = nil;
        if (![ctx canEvaluatePolicy:policy error:&error] || ctx.biometryType != LABiometryTypeTouchID) {
            return error.code == LAErrorBiometryLockout ? -2 : -1;
        }
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        __block int result = 0;
        [ctx evaluatePolicy:policy localizedReason:@"Unlock Adult Content in DeepCut"
                      reply:^(BOOL success, NSError *failure) {
            if (success) result = 1;
            else if (failure.code == LAErrorBiometryLockout) result = -2;
            else if (failure.code == LAErrorAuthenticationFailed) result = -3;
            dispatch_semaphore_signal(done);
        }];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC))) {
            [ctx invalidate];
            return 0;
        }
        [ctx invalidate];
        return result;
    }
}
