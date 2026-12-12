#import <CoreAudio/CoreAudio.h>
#import <CoreAudio/AudioHardwareTapping.h>
#import <CoreAudio/CATapDescription.h>
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <ServiceManagement/ServiceManagement.h>
#include <libproc.h>
#include <unistd.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include "tap_shim.h"

extern pid_t responsibility_get_pid_responsible_for_pid(pid_t);

struct av_session {
    AudioObjectID tap;
    AudioObjectID aggregate;
    AudioDeviceIOProcID io_proc;
    atomic_uint gain_bits;
    atomic_uint in_peak_bits;
    atomic_uint out_peak_bits;
};

static inline unsigned float_bits(float f) {
    unsigned u;
    memcpy(&u, &f, sizeof u);
    return u;
}

static inline float bits_float(unsigned u) {
    float f;
    memcpy(&f, &u, sizeof f);
    return f;
}

static inline void peak_max(atomic_uint *slot, float v) {
    unsigned nb = float_bits(v);
    unsigned cur = atomic_load_explicit(slot, memory_order_relaxed);
    while (nb > cur &&
           !atomic_compare_exchange_weak_explicit(slot, &cur, nb, memory_order_relaxed, memory_order_relaxed)) {
    }
}

static OSStatus get_prop(AudioObjectID obj, AudioObjectPropertySelector sel, UInt32 qsize, const void *q,
                         UInt32 size, void *out) {
    AudioObjectPropertyAddress addr = {sel, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    UInt32 sz = size;
    return AudioObjectGetPropertyData(obj, &addr, qsize, q, &sz, out);
}

static void fill_group_name(char *dst, size_t cap, pid_t gpid, const char *bundle_id) {
    NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:gpid];
    NSString *name = app.localizedName;
    if (name.length) {
        snprintf(dst, cap, "%s", name.UTF8String);
        return;
    }
    char buf[256] = {0};
    if (proc_name(gpid, buf, sizeof buf) > 0 && buf[0]) {
        snprintf(dst, cap, "%s", buf);
        return;
    }
    snprintf(dst, cap, "%s", bundle_id);
}

int32_t av_list_processes(av_process *out, int32_t capacity) {
    AudioObjectPropertyAddress addr = {kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyScopeGlobal,
                                       kAudioObjectPropertyElementMain};
    UInt32 size = 0;
    OSStatus st = AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr, 0, NULL, &size);
    if (st != noErr) return -(int32_t)st;
    AudioObjectID *ids = malloc(size ? size : 1);
    if (!ids) return -1;
    st = AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0, NULL, &size, ids);
    if (st != noErr) {
        free(ids);
        return -(int32_t)st;
    }
    int32_t count = 0;
    pid_t self_pid = getpid();
    UInt32 n = size / sizeof(AudioObjectID);
    for (UInt32 i = 0; i < n && count < capacity; i++) {
        av_process *p = &out[count];
        memset(p, 0, sizeof *p);
        p->object_id = ids[i];
        pid_t pid = 0;
        if (get_prop(ids[i], kAudioProcessPropertyPID, 0, NULL, sizeof pid, &pid) != noErr) continue;
        if (pid == self_pid) continue;
        p->pid = pid;
        UInt32 running = 0;
        if (get_prop(ids[i], kAudioProcessPropertyIsRunningOutput, 0, NULL, sizeof running, &running) == noErr)
            p->running_output = running != 0;
        CFStringRef bid = NULL;
        if (get_prop(ids[i], kAudioProcessPropertyBundleID, 0, NULL, sizeof bid, &bid) == noErr && bid) {
            CFStringGetCString(bid, p->bundle_id, sizeof p->bundle_id, kCFStringEncodingUTF8);
            CFRelease(bid);
        }
        pid_t gpid = responsibility_get_pid_responsible_for_pid(pid);
        if (gpid <= 0) gpid = pid;
        p->group_pid = gpid;
        fill_group_name(p->group_name, sizeof p->group_name, gpid, p->bundle_id);
        count++;
    }
    free(ids);
    return count;
}

void av_set_gain(av_session *s, float gain) {
    atomic_store_explicit(&s->gain_bits, float_bits(gain), memory_order_relaxed);
}

void av_take_peaks(av_session *s, float *in_peak, float *out_peak) {
    *in_peak = bits_float(atomic_exchange_explicit(&s->in_peak_bits, 0, memory_order_relaxed));
    *out_peak = bits_float(atomic_exchange_explicit(&s->out_peak_bits, 0, memory_order_relaxed));
}

static OSStatus start_aggregate(av_session *s, NSString *tap_uid, int32_t pid, const char *uid) {
    NSString *output_uid;
    if (uid) {
        output_uid = [NSString stringWithUTF8String:uid];
        if (!output_uid) return kAudioHardwareIllegalOperationError;
    } else {
        OSStatus st;
        AudioObjectID out_dev = kAudioObjectUnknown;
        st = get_prop(kAudioObjectSystemObject, kAudioHardwarePropertyDefaultOutputDevice, 0, NULL, sizeof out_dev,
                      &out_dev);
        if (st != noErr) return st;
        CFStringRef out_uid = NULL;
        st = get_prop(out_dev, kAudioDevicePropertyDeviceUID, 0, NULL, sizeof out_uid, &out_uid);
        if (st != noErr) return st;
        if (!out_uid) return kAudioHardwareUnspecifiedError;
        output_uid = CFBridgingRelease(out_uid);
    }
    OSStatus st;

    NSDictionary *agg = @{
        @kAudioAggregateDeviceUIDKey : [NSUUID UUID].UUIDString,
        @kAudioAggregateDeviceNameKey : [NSString stringWithFormat:@"volara-%d", pid],
        @kAudioAggregateDeviceIsPrivateKey : @YES,
        @kAudioAggregateDeviceMainSubDeviceKey : output_uid,
        @kAudioAggregateDeviceSubDeviceListKey : @[ @{@kAudioSubDeviceUIDKey : output_uid} ],
        @kAudioAggregateDeviceTapListKey : @[ @{
            @kAudioSubTapUIDKey : tap_uid,
            @kAudioSubTapDriftCompensationKey : @YES
        } ],
        @kAudioAggregateDeviceTapAutoStartKey : @YES,
    };
    st = AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)agg, &s->aggregate);
    if (st != noErr) return st;

    st = AudioDeviceCreateIOProcIDWithBlock(
        &s->io_proc, s->aggregate, NULL,
        ^(const AudioTimeStamp *t0, const AudioBufferList *in, const AudioTimeStamp *t1,
          AudioBufferList *outl, const AudioTimeStamp *t2) {
            (void)t0; (void)t1; (void)t2;
            float g = bits_float(atomic_load_explicit(&s->gain_bits, memory_order_relaxed));
            UInt32 nin = in ? in->mNumberBuffers : 0;
            UInt32 nout = outl ? outl->mNumberBuffers : 0;
            float in_max = 0.0f, out_max = 0.0f;
            const float *src = NULL;
            UInt32 in_ch = 0, in_frames = 0;
            if (nin > 0) {
                const AudioBuffer *tb = &in->mBuffers[nin - 1];
                in_ch = tb->mNumberChannels ? tb->mNumberChannels : 1;
                src = (const float *)tb->mData;
                in_frames = tb->mDataByteSize / sizeof(float) / in_ch;
                for (UInt32 i = 0; i < in_frames * in_ch; i++) {
                    float ax = fabsf(src[i]);
                    if (ax > in_max) in_max = ax;
                }
            }
            UInt32 total_out_ch = 0;
            for (UInt32 b = 0; b < nout; b++) total_out_ch += outl->mBuffers[b].mNumberChannels;
            UInt32 chan = 0;
            for (UInt32 b = 0; b < nout; b++) {
                AudioBuffer *ob = &outl->mBuffers[b];
                float *dst = (float *)ob->mData;
                UInt32 och = ob->mNumberChannels ? ob->mNumberChannels : 1;
                UInt32 out_frames = ob->mDataByteSize / sizeof(float) / och;
                UInt32 frames = in_frames < out_frames ? in_frames : out_frames;
                for (UInt32 f = 0; f < out_frames; f++) {
                    for (UInt32 c = 0; c < och; c++) {
                        float y = 0.0f;
                        if (src && f < frames) {
                            UInt32 k = chan + c;
                            float x;
                            if (total_out_ch == 1 && in_ch > 1)
                                x = (src[f * in_ch] + src[f * in_ch + 1]) * 0.5f;
                            else if (k < in_ch)
                                x = src[f * in_ch + k];
                            else
                                x = 0.0f;
                            y = x * g;
                        }
                        float ay = fabsf(y);
                        if (ay > out_max) out_max = ay;
                        dst[f * och + c] = y;
                    }
                }
                chan += och;
            }
            peak_max(&s->in_peak_bits, in_max);
            peak_max(&s->out_peak_bits, out_max);
        });
    if (st != noErr) goto fail_agg;

    st = AudioDeviceStart(s->aggregate, s->io_proc);
    if (st != noErr) goto fail_proc;

    return noErr;

fail_proc:
    AudioDeviceDestroyIOProcID(s->aggregate, s->io_proc);
fail_agg:
    AudioHardwareDestroyAggregateDevice(s->aggregate);
    return st;
}

int32_t av_start(int32_t pid, float gain, const char *output_uid, av_session **out) {
    AudioObjectID proc = kAudioObjectUnknown;
    pid_t qpid = pid;
    OSStatus st = get_prop(kAudioObjectSystemObject, kAudioHardwarePropertyTranslatePIDToProcessObject,
                           sizeof qpid, &qpid, sizeof proc, &proc);
    if (st != noErr) return (int32_t)st;
    if (proc == kAudioObjectUnknown) {
        fprintf(stderr, "pid %d has no Core Audio process (is it playing audio?)\n", pid);
        return -1;
    }

    av_session *s = calloc(1, sizeof *s);
    if (!s) return -1;
    atomic_init(&s->gain_bits, float_bits(gain));
    atomic_init(&s->in_peak_bits, 0);
    atomic_init(&s->out_peak_bits, 0);

    CATapDescription *desc = [[CATapDescription alloc] initStereoMixdownOfProcesses:@[ @(proc) ]];
    desc.UUID = [NSUUID UUID];
    desc.muteBehavior = CATapMutedWhenTapped;
    desc.privateTap = YES;

    st = AudioHardwareCreateProcessTap(desc, &s->tap);
    if (st != noErr) {
        free(s);
        return (int32_t)st;
    }

    AudioStreamBasicDescription fmt;
    st = get_prop(s->tap, kAudioTapPropertyFormat, 0, NULL, sizeof fmt, &fmt);
    if (st != noErr) goto fail_tap;
    fprintf(stderr, "tap format: %.0f Hz, %u ch, %u bits, flags 0x%x, %s\n", fmt.mSampleRate,
            (unsigned)fmt.mChannelsPerFrame, (unsigned)fmt.mBitsPerChannel, (unsigned)fmt.mFormatFlags,
            (fmt.mFormatFlags & kAudioFormatFlagIsNonInterleaved) ? "non-interleaved" : "interleaved");
    if (fmt.mFormatID != kAudioFormatLinearPCM || !(fmt.mFormatFlags & kAudioFormatFlagIsFloat) ||
        fmt.mBitsPerChannel != 32) {
        fprintf(stderr, "tap format is not Float32 PCM, cannot continue\n");
        st = kAudioDeviceUnsupportedFormatError;
        goto fail_tap;
    }

    st = start_aggregate(s, desc.UUID.UUIDString, pid, output_uid);
    if (st != noErr) goto fail_tap;
    *out = s;
    return 0;

fail_tap:
    AudioHardwareDestroyProcessTap(s->tap);
    free(s);
    return (int32_t)st;
}

void av_stop(av_session *s) {
    if (!s) return;
    AudioDeviceStop(s->aggregate, s->io_proc);
    AudioDeviceDestroyIOProcID(s->aggregate, s->io_proc);
    AudioHardwareDestroyAggregateDevice(s->aggregate);
    AudioHardwareDestroyProcessTap(s->tap);
    free(s);
}

int32_t av_app_icon_png(int32_t pid, uint8_t **out, int32_t *len) {
    @autoreleasepool {
        NSImage *icon = [NSRunningApplication runningApplicationWithProcessIdentifier:pid].icon;
        if (!icon) return -1;
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                                         pixelsWide:128
                                                                         pixelsHigh:128
                                                                      bitsPerSample:8
                                                                    samplesPerPixel:4
                                                                           hasAlpha:YES
                                                                           isPlanar:NO
                                                                     colorSpaceName:NSDeviceRGBColorSpace
                                                                        bytesPerRow:0
                                                                       bitsPerPixel:0];
        [NSGraphicsContext saveGraphicsState];
        [NSGraphicsContext setCurrentContext:[NSGraphicsContext graphicsContextWithBitmapImageRep:rep]];
        [icon drawInRect:NSMakeRect(0, 0, 128, 128)
                fromRect:NSZeroRect
               operation:NSCompositingOperationCopy
                fraction:1.0];
        [NSGraphicsContext restoreGraphicsState];
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (!png.length) return -1;
        uint8_t *buf = malloc(png.length);
        if (!buf) return -1;
        memcpy(buf, png.bytes, png.length);
        *out = buf;
        *len = (int32_t)png.length;
        return 0;
    }
}

void av_free(void *p) {
    free(p);
}

int32_t av_list_outputs(av_output *out, int32_t cap) {
    AudioObjectPropertyAddress addr = {kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal,
                                       kAudioObjectPropertyElementMain};
    UInt32 size = 0;
    OSStatus st = AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr, 0, NULL, &size);
    if (st != noErr) return -(int32_t)st;
    AudioObjectID *ids = malloc(size ? size : 1);
    if (!ids) return -1;
    st = AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0, NULL, &size, ids);
    if (st != noErr) {
        free(ids);
        return -(int32_t)st;
    }
    AudioObjectID default_dev = kAudioObjectUnknown;
    get_prop(kAudioObjectSystemObject, kAudioHardwarePropertyDefaultOutputDevice, 0, NULL, sizeof default_dev,
             &default_dev);
    int32_t count = 0;
    UInt32 n = size / sizeof(AudioObjectID);
    for (UInt32 i = 0; i < n && count < cap; i++) {
        AudioObjectPropertyAddress streams = {kAudioDevicePropertyStreams, kAudioObjectPropertyScopeOutput,
                                              kAudioObjectPropertyElementMain};
        UInt32 ssize = 0;
        if (AudioObjectGetPropertyDataSize(ids[i], &streams, 0, NULL, &ssize) != noErr || ssize == 0) continue;
        UInt32 alive = 0;
        if (get_prop(ids[i], kAudioDevicePropertyDeviceIsAlive, 0, NULL, sizeof alive, &alive) != noErr || !alive)
            continue;
        CFStringRef name = NULL;
        if (get_prop(ids[i], kAudioObjectPropertyName, 0, NULL, sizeof name, &name) != noErr || !name) continue;
        CFStringRef uid = NULL;
        if (get_prop(ids[i], kAudioDevicePropertyDeviceUID, 0, NULL, sizeof uid, &uid) != noErr || !uid) {
            CFRelease(name);
            continue;
        }
        av_output *o = &out[count];
        memset(o, 0, sizeof *o);
        Boolean ok = CFStringGetCString(name, o->name, sizeof o->name, kCFStringEncodingUTF8) &&
                     CFStringGetCString(uid, o->uid, sizeof o->uid, kCFStringEncodingUTF8);
        CFRelease(name);
        CFRelease(uid);
        if (!ok || strncmp(o->name, "volara-", 7) == 0) continue;
        o->is_default = ids[i] == default_dev;
        count++;
    }
    free(ids);
    return count;
}

static dispatch_queue_t outputs_queue;

void av_watch_outputs(void (*on_change)(void)) {
    outputs_queue = dispatch_queue_create("volara.outputs", DISPATCH_QUEUE_SERIAL);
    AudioObjectPropertyAddress selectors[2] = {
        {kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
        {kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
    };
    for (int i = 0; i < 2; i++) {
        AudioObjectAddPropertyListenerBlock(kAudioObjectSystemObject, &selectors[i], outputs_queue,
                                            ^(UInt32 count, const AudioObjectPropertyAddress *addresses) {
                                                (void)count;
                                                (void)addresses;
                                                on_change();
                                            });
    }
}

static NSStatusItem *status_item;
static void (*status_click)(void);

@interface AVStatusTarget : NSObject
- (void)clicked:(id)sender;
@end

@implementation AVStatusTarget
- (void)clicked:(id)sender {
    if (status_click) status_click();
}
@end

static AVStatusTarget *status_target;

void av_status_item_install(void (*on_click)(void)) {
    @autoreleasepool {
        status_click = on_click;
        status_target = [AVStatusTarget new];
        status_item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
        NSImage *image = [NSImage imageWithSystemSymbolName:@"slider.vertical.3" accessibilityDescription:@"Volara"];
        image.template = YES;
        status_item.button.image = image;
        status_item.button.toolTip = @"Volara";
        status_item.button.target = status_target;
        status_item.button.action = @selector(clicked:);
        fprintf(stderr, "status item installed\n");
    }
}

void av_present_popup(void *ns_view) {
    @autoreleasepool {
        NSWindow *win = [(__bridge NSView *)ns_view window];
        if (!win) return;
        [[win standardWindowButton:NSWindowCloseButton] setHidden:YES];
        [[win standardWindowButton:NSWindowMiniaturizeButton] setHidden:YES];
        [[win standardWindowButton:NSWindowZoomButton] setHidden:YES];
        win.titleVisibility = NSWindowTitleHidden;
        win.titlebarAppearsTransparent = YES;
        win.movable = NO;
        win.opaque = NO;
        win.backgroundColor = [NSColor clearColor];
        win.hasShadow = YES;

        NSWindow *bar = status_item.button.window;
        if (bar) {
            NSRect anchor = bar.frame;
            NSRect visible = (bar.screen ?: [NSScreen mainScreen]).visibleFrame;
            NSSize size = win.frame.size;
            CGFloat x = NSMidX(anchor) - size.width / 2;
            x = MAX(NSMinX(visible), MIN(x, NSMaxX(visible) - size.width));
            [win setFrameTopLeftPoint:NSMakePoint(x, NSMinY(anchor) - 6)];
        }
        [win makeKeyAndOrderFront:nil];
        [NSApp activateIgnoringOtherApps:YES];
    }
}

int32_t av_login_item_status(void) {
    return (int32_t)SMAppService.mainAppService.status;
}

int32_t av_login_item_set(bool enabled) {
    @autoreleasepool {
        NSError *error = nil;
        SMAppService *service = SMAppService.mainAppService;
        BOOL ok = enabled ? [service registerAndReturnError:&error] : [service unregisterAndReturnError:&error];
        if (ok) return 0;
        fprintf(stderr, "login item %s failed: %s\n", enabled ? "register" : "unregister",
                error.localizedDescription.UTF8String ?: "unknown error");
        return error && error.code != 0 ? (int32_t)error.code : -1;
    }
}

void av_login_item_open_settings(void) {
    [SMAppService openSystemSettingsLoginItems];
}
