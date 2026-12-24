// SPDX-License-Identifier: MIT OR Apache-2.0
#import <AVFoundation/AVFoundation.h>
#include <stdint.h>
#include <math.h>

// On a worker: measure loudness every 100 ms in a few short sections of a local
// movie. No audio, transcript or movie path is sent to a caption service.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static bool sample(AVURLAsset *asset, AVAssetTrack *track, int start, int width, float *out) {
    NSError *error = nil;
    AVAssetReader *reader = [AVAssetReader assetReaderWithAsset:asset error:&error];
    NSDictionary *settings = @{AVFormatIDKey:@(kAudioFormatLinearPCM), AVLinearPCMBitDepthKey:@16,
        AVLinearPCMIsFloatKey:@NO, AVLinearPCMIsBigEndianKey:@NO, AVLinearPCMIsNonInterleaved:@NO};
    AVAssetReaderTrackOutput *output = [AVAssetReaderTrackOutput assetReaderTrackOutputWithTrack:track outputSettings:settings];
    if (!reader || ![reader canAddOutput:output]) return false;
    [reader addOutput:output];
    reader.timeRange = CMTimeRangeMake(CMTimeMake(start,10), CMTimeMake(width,10));
    if (![reader startReading]) return false;
    CMSampleBufferRef buffer;
    int seen = 0;
    while ((buffer = [output copyNextSampleBuffer])) {
        const AudioStreamBasicDescription *format = CMAudioFormatDescriptionGetStreamBasicDescription(CMSampleBufferGetFormatDescription(buffer));
        double at = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(buffer));
        CMBlockBufferRef block = CMSampleBufferGetDataBuffer(buffer);
        int channels = format ? format->mChannelsPerFrame : 0;
        if (block && channels > 0 && channels <= 16 && isfinite(at) && format->mSampleRate > 0) {
            size_t bytes = CMBlockBufferGetDataLength(block);
            char *raw = NULL;
            size_t contiguous = 0;
            if (CMBlockBufferGetDataPointer(block,0,&contiguous,NULL,&raw) == kCMBlockBufferNoErr && contiguous == bytes && raw) {
                const int16_t *pcm = (const int16_t *)raw;
                size_t frames = bytes/(channels*sizeof(int16_t));
                for (size_t i = 0; i < frames; i += 480) {
                    double pos = (at+i/format->mSampleRate)*10-start;
                    if (pos < 0 || pos >= width) continue;
                    int bin = (int)pos;
                    size_t end = MIN(i+480,frames);
                    double peak = 0;
                    for (int c=0; c<channels; c++) {
                        double energy=0;
                        for (size_t j=i; j<end; j+=4) {
                            double v=pcm[j*channels+c];
                            energy+=v*v;
                        }
                        peak=fmax(peak,energy*4/(end-i));
                    }
                    out[bin]=fmaxf(out[bin],(float)(10*log10(1+peak)));
                    seen++;
                }
            }
        }
        CFRelease(buffer);
    }
    return reader.status == AVAssetReaderStatusCompleted && seen > width;
}

int drift_dialogue(const char *path, int32_t *starts, float *levels, int count, int capacity) {
    @autoreleasepool {
        @try {
            NSString *name = [NSString stringWithUTF8String:path];
            if (!name || count < 2 || capacity < 1) return 0;
            AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:name] options:nil];
            AVAssetTrack *track = [asset tracksWithMediaType:AVMediaTypeAudio].firstObject;
            double seconds = CMTimeGetSeconds(asset.duration);
            if (!track || !isfinite(seconds) || seconds < 120 || seconds > 86400) return 0;
            int length = (int)(seconds*10);
            int width = MIN(capacity,length/count);
            for (int n=0; n<count; n++) {
                @autoreleasepool {
                    int start = (int)((n+0.5)*length/count)-width/2;
                    starts[n]=start;
                    if (!sample(asset,track,start,width,levels+n*capacity)) return 0;
                }
            }
            return width;
        } @catch (NSException *error) {
            return 0;
        }
    }
}
#pragma clang diagnostic pop
