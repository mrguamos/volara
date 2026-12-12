#ifndef TAP_SHIM_H
#define TAP_SHIM_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int32_t pid;
    uint32_t object_id;
    bool running_output;
    char bundle_id[256];
    int32_t group_pid;
    char group_name[256];
} av_process;

typedef struct {
    char uid[256];
    char name[256];
    bool is_default;
} av_output;

typedef struct av_session av_session;

int32_t av_list_processes(av_process *out, int32_t capacity);
int32_t av_start(int32_t pid, float gain, const char *output_uid, av_session **out);
void av_set_gain(av_session *session, float gain);
void av_take_peaks(av_session *session, float *in_peak, float *out_peak);
void av_stop(av_session *session);
int32_t av_app_icon_png(int32_t pid, uint8_t **out, int32_t *len);
void av_free(void *p);
int32_t av_list_outputs(av_output *out, int32_t cap);
void av_watch_outputs(void (*on_change)(void));

void av_status_item_install(void (*on_click)(void));
void av_present_popup(void *ns_view);

int32_t av_login_item_status(void);
int32_t av_login_item_set(bool enabled);
void av_login_item_open_settings(void);

#endif
