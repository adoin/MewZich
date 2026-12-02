#ifndef MEWZICH_DECODER_V1_H
#define MEWZICH_DECODER_V1_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
#define MEWZICH_DECODER_ABI_VERSION 1u
#define MEWZICH_PCM_F32_INTERLEAVED 1u
#if defined(_WIN32)
#define MEWZICH_EXPORT __declspec(dllexport)
#else
#define MEWZICH_EXPORT __attribute__((visibility("default")))
#endif
/* Strings: immutable NUL-terminated UTF-8. No allocator crosses this API.
 * The host owns PCM buffers; the plugin owns its per-stream handle.
 * All calls for a handle are serial; never throw/unwind across the ABI.
 * Do not write to stdout. It carries the helper's PCM protocol. */
typedef struct {
    uint32_t sample_rate;
    uint16_t channels;
    uint16_t sample_format;
    uint64_t total_frames; /* 0 = unknown; frames, not interleaved samples */
} MewZichStreamInfo;
typedef struct {
    uint32_t abi_version;
    uint32_t struct_size;
    const char *id;
    const char *display_name;
    const char *extensions; /* e.g. "flac,oga"; advisory only */
    void *(*open)(const char *absolute_utf8_path, MewZichStreamInfo *info);
    int64_t (*read)(void *handle, float *output, size_t capacity_samples);
    int32_t (*seek)(void *handle, uint64_t position_ms); /* optional; 0 = success */
    void (*close)(void *handle);
} MewZichDecoderV1;
MEWZICH_EXPORT const MewZichDecoderV1 *mewzich_decoder_v1(void);
#ifdef __cplusplus
}
#endif
#endif
