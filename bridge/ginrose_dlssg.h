/* SPDX-License-Identifier: MIT */
/*
 * The bridge between Rosemary and NVIDIA DLSS: Frame Generation, and Super
 * Resolution, which at the drawn size is anti-aliasing alone (DLAA).
 *
 * Ginrose builds this bridge on the player's own machine, from this file,
 * dlssg.c, and NVIDIA's NGX SDK as NVIDIA publishes it: nothing of NVIDIA's
 * is ever distributed with Ginrose or Rosemary. Rosemary only knows this
 * header's functions, which name no NGX type.
 *
 * Every function returning uint32_t returns 0 on success, or else the NGX
 * result code that failed.
 */
#ifndef GINROSE_DLSSG_H
#define GINROSE_DLSSG_H

#include <stdint.h>
#include <vulkan/vulkan.h>

/* Bumped when any function or structure below changes. */
#define GINROSE_DLSSG_ABI 3

/* What ginrose_dlssg_use asks for. */
#define GINROSE_DLSS_FRAMES 1u  /* Frame Generation */
#define GINROSE_DLSS_PICTURE 2u /* Super Resolution and DLAA */

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ginrose_dlssg_image {
    VkImage image; /* VK_NULL_HANDLE when an optional image is not given */
    VkImageView view;
    VkFormat format;
    uint32_t width;
    uint32_t height;
} ginrose_dlssg_image;

typedef struct ginrose_dlssg_frame {
    ginrose_dlssg_image backbuffer; /* the frame drawn, with its interface */
    ginrose_dlssg_image depth;
    ginrose_dlssg_image motion;   /* to the previous frame, in pixels */
    ginrose_dlssg_image hudless;  /* optional: the frame before its interface */
    ginrose_dlssg_image output;   /* gets the frame between the last two */
    /* Row-major, as clip = M * position. */
    float view_to_clip[16];
    float clip_to_view[16];
    float clip_to_prev_clip[16];
    float prev_clip_to_clip[16];
    float camera_position[3];
    float camera_up[3];
    float camera_right[3];
    float camera_forward[3];
    float camera_near;
    float camera_far;
    float camera_fov; /* vertical, in radians */
    float aspect_ratio;
    uint32_t depth_inverted;
    uint32_t reset; /* the camera jumped: nothing to blend with */
    /* Frames made between each two drawn: 1 for 2x, 3 for 4x. Each is made
     * by its own call, `multi_frame_index` 1 (the earliest) to the count. */
    uint32_t multi_frame_count;
    uint32_t multi_frame_index;
} ginrose_dlssg_frame;

/* One picture to clean up, and to enlarge when `output` is larger. */
typedef struct ginrose_dlss_picture {
    ginrose_dlssg_image color; /* in a display encoding, from 0 to 1 */
    ginrose_dlssg_image depth;
    ginrose_dlssg_image motion; /* to the previous frame, in pixels of `color` */
    ginrose_dlssg_image output;
    float jitter_x; /* in pixels of `color`, from -0.5 to 0.5, y down */
    float jitter_y;
    uint32_t reset; /* the camera jumped: forget the frames before */
} ginrose_dlss_picture;

typedef struct ginrose_dlssg_stats {
    uint64_t evaluated; /* frames NVIDIA made */
    uint64_t failed;
    uint32_t last_result;
} ginrose_dlssg_stats;

uint32_t ginrose_dlssg_abi(void);

/* Which of GINROSE_DLSS_* the calls below are for. Called once, first. */
void ginrose_dlssg_use(uint32_t features);

/* Extensions to enable when the instance and the device are created. The
 * names stay valid until ginrose_dlssg_shutdown. */
uint32_t ginrose_dlssg_instance_extensions(uint32_t *count, const char *const **names);
uint32_t ginrose_dlssg_device_extensions(VkInstance instance, VkPhysicalDevice physical,
                                         uint32_t *count, const char *const **names);

/* Starts NGX on the device and checks what is used is available on it.
 * `log_dir` gets NGX's own log. */
uint32_t ginrose_dlssg_init(VkInstance instance, VkPhysicalDevice physical, VkDevice device,
                            PFN_vkGetInstanceProcAddr instance_proc,
                            PFN_vkGetDeviceProcAddr device_proc, const char *log_dir);

uint32_t ginrose_dlssg_create(VkCommandBuffer commands, uint32_t width, uint32_t height,
                              VkFormat backbuffer, void **feature);
uint32_t ginrose_dlssg_evaluate(void *feature, VkCommandBuffer commands,
                                const ginrose_dlssg_frame *frame);
uint32_t ginrose_dlss_picture_create(VkCommandBuffer commands, uint32_t width, uint32_t height,
                                     uint32_t output_width, uint32_t output_height,
                                     uint32_t depth_inverted, void **feature);
uint32_t ginrose_dlss_picture_evaluate(void *feature, VkCommandBuffer commands,
                                       const ginrose_dlss_picture *picture);
void ginrose_dlssg_stats_get(ginrose_dlssg_stats *stats);
/* The most frames the device can make between each two drawn: 1 when it
 * only does 2x. Valid after init. */
uint32_t ginrose_dlssg_multi_frame_max(void);
void ginrose_dlssg_release(void *feature);
void ginrose_dlssg_shutdown(VkDevice device);

#ifdef __cplusplus
}
#endif

#endif
