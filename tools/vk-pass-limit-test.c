/* More render passes in one command buffer than Metal takes in one of its
 * own (track M25, Mesa patch 05): macOS's kernel refuses a Metal command
 * buffer of ~40,000 passes, KosmicKrisp loses the device, and Windows 11
 * on Arm froze in its "add a user" dialog that way (2026-12-28).
 *
 *   vk-pass-limit-test [passes]        default 40000
 *
 * One VkCommandBuffer of that many passes on a 64x64 image. Pass i keeps
 * what is there (LOAD) and clears one pixel, i modulo the image, to a
 * colour made from i; every 100th pass copies the image to a second one
 * and back, so compute or blit encoders come between. At the end each
 * pixel must hold the colour of the last pass that wrote it: a pass lost
 * or run out of order where the driver splits the work shows up as a wrong
 * pixel. The loader is opened by name, as DXVK does (DYLD_LIBRARY_PATH,
 * VK_ICD_FILENAMES: scripts/test.sh). Exit 0 pass, 1 fail, 77 no Vulkan.
 */
#define VK_NO_PROTOTYPES
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>

#define DIM 64
#define F(n) PFN_##n n = (PFN_##n)gipa(inst, #n)
#define OK(e) do { VkResult r_ = (e); if (r_) { printf("FAIL: %s: VkResult %d\n", #e, r_); return 1; } } while (0)

static uint32_t colour(uint32_t i) { return 0xff000000u | ((i * 2654435761u) >> 8); }

int main(int argc, char **argv)
{
    uint32_t passes = argc > 1 ? (uint32_t)strtoul(argv[1], NULL, 0) : 40000;
#ifdef __APPLE__
    void *lib = dlopen("libvulkan.1.dylib", RTLD_NOW);
#else
    void *lib = dlopen("libvulkan.so.1", RTLD_NOW);
#endif
    PFN_vkGetInstanceProcAddr gipa = lib ? (PFN_vkGetInstanceProcAddr)dlsym(lib, "vkGetInstanceProcAddr") : NULL;
    if (!gipa) { printf("no Vulkan loader\n"); return 77; }
    VkInstance inst = NULL;
    F(vkCreateInstance);
    VkApplicationInfo app = { VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3 };
    const char *iext[] = { "VK_KHR_portability_enumeration" };
    VkInstanceCreateInfo ici = { VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app };
#ifdef __APPLE__
    ici.flags = VK_INSTANCE_CREATE_ENUMERATE_PORTABILITY_BIT_KHR;
    ici.enabledExtensionCount = 1;
    ici.ppEnabledExtensionNames = iext;
#else
    (void)iext;
#endif
    if (vkCreateInstance(&ici, NULL, &inst)) { printf("no Vulkan instance\n"); return 77; }
    F(vkEnumeratePhysicalDevices); F(vkGetPhysicalDeviceProperties); F(vkGetPhysicalDeviceMemoryProperties);
    F(vkGetPhysicalDeviceQueueFamilyProperties);
    F(vkCreateDevice); F(vkGetDeviceQueue); F(vkCreateImage); F(vkGetImageMemoryRequirements); F(vkAllocateMemory);
    F(vkBindImageMemory); F(vkCreateImageView); F(vkCreateBuffer); F(vkGetBufferMemoryRequirements); F(vkBindBufferMemory);
    F(vkMapMemory); F(vkCreateCommandPool); F(vkAllocateCommandBuffers); F(vkBeginCommandBuffer); F(vkEndCommandBuffer);
    F(vkCmdPipelineBarrier); F(vkCmdBeginRendering); F(vkCmdEndRendering); F(vkCmdClearAttachments); F(vkCmdCopyImage);
    F(vkCmdClearColorImage); F(vkCmdCopyImageToBuffer); F(vkCreateFence); F(vkQueueSubmit); F(vkWaitForFences);
    F(vkResetCommandBuffer); F(vkResetFences); F(vkDeviceWaitIdle); F(vkDestroyDevice); F(vkDestroyInstance);
    uint32_t n = 1;
    VkPhysicalDevice pd = NULL;
    vkEnumeratePhysicalDevices(inst, &n, &pd);
    if (!n || !pd) { printf("no Vulkan device\n"); return 77; }
    VkPhysicalDeviceProperties props;
    vkGetPhysicalDeviceProperties(pd, &props);
    if (props.apiVersion < VK_API_VERSION_1_3) { printf("%s is below Vulkan 1.3\n", props.deviceName); return 77; }
    VkQueueFamilyProperties qf[16];
    uint32_t nqf = 16, fam = 0;
    vkGetPhysicalDeviceQueueFamilyProperties(pd, &nqf, qf);
    while (fam < nqf && !(qf[fam].queueFlags & VK_QUEUE_GRAPHICS_BIT)) fam++;
    if (fam == nqf) { printf("no graphics queue\n"); return 77; }
    float prio = 1;
    VkDeviceQueueCreateInfo qci = { VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = fam, .queueCount = 1, .pQueuePriorities = &prio };
    VkPhysicalDeviceVulkan13Features f13 = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = VK_TRUE };
    VkDeviceCreateInfo dci = { VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f13, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qci };
    VkDevice dev;
    OK(vkCreateDevice(pd, &dci, NULL, &dev));
    VkQueue q;
    vkGetDeviceQueue(dev, fam, 0, &q);
    VkPhysicalDeviceMemoryProperties mp;
    vkGetPhysicalDeviceMemoryProperties(pd, &mp);

    VkImage img[2];
    VkImageView view = VK_NULL_HANDLE;
    const VkImageSubresourceRange all = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 };
    for (int i = 0; i < 2; i++) {
        VkImageCreateInfo ii = { VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = VK_FORMAT_R8G8B8A8_UNORM,
            .extent = { DIM, DIM, 1 }, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT, .tiling = VK_IMAGE_TILING_OPTIMAL,
            .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT };
        OK(vkCreateImage(dev, &ii, NULL, &img[i]));
        VkMemoryRequirements mr;
        vkGetImageMemoryRequirements(dev, img[i], &mr);
        uint32_t t = 0;
        while (!(mr.memoryTypeBits & (1u << t))) t++;
        VkMemoryAllocateInfo ai = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = mr.size, .memoryTypeIndex = t };
        VkDeviceMemory m;
        OK(vkAllocateMemory(dev, &ai, NULL, &m));
        OK(vkBindImageMemory(dev, img[i], m, 0));
    }
    VkImageViewCreateInfo vi = { VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = img[0], .viewType = VK_IMAGE_VIEW_TYPE_2D,
        .format = VK_FORMAT_R8G8B8A8_UNORM, .subresourceRange = all };
    OK(vkCreateImageView(dev, &vi, NULL, &view));
    VkBufferCreateInfo bi = { VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = DIM * DIM * 4, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT };
    VkBuffer buf;
    OK(vkCreateBuffer(dev, &bi, NULL, &buf));
    VkMemoryRequirements mr;
    vkGetBufferMemoryRequirements(dev, buf, &mr);
    const VkMemoryPropertyFlags host = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    uint32_t t = 0;
    while (t < mp.memoryTypeCount && (!(mr.memoryTypeBits & (1u << t)) || (mp.memoryTypes[t].propertyFlags & host) != host)) t++;
    if (t == mp.memoryTypeCount) { printf("FAIL: no host-coherent memory\n"); return 1; }
    VkMemoryAllocateInfo ai = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = mr.size, .memoryTypeIndex = t };
    VkDeviceMemory bm;
    OK(vkAllocateMemory(dev, &ai, NULL, &bm));
    OK(vkBindBufferMemory(dev, buf, bm, 0));
    uint32_t *px;
    OK(vkMapMemory(dev, bm, 0, VK_WHOLE_SIZE, 0, (void **)&px));

    VkCommandPoolCreateInfo pi = { VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, .queueFamilyIndex = fam };
    VkCommandPool pool;
    OK(vkCreateCommandPool(dev, &pi, NULL, &pool));
    VkCommandBufferAllocateInfo ca = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1 };
    VkCommandBuffer cb;
    OK(vkAllocateCommandBuffers(dev, &ca, &cb));
    VkFenceCreateInfo fi = { VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
    VkFence fence;
    OK(vkCreateFence(dev, &fi, NULL, &fence));
    VkMemoryBarrier mb = { VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT };
#define BARRIER() vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 1, &mb, 0, NULL, 0, NULL)

    /* twice: the second recording reuses the command buffer the first one
     * grew, after a reset; a short one, so a leftover would show */
    for (int round = 0; round < 2; round++) {
        uint32_t count = round ? 3000 : passes;
        VkCommandBufferBeginInfo be = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT };
        OK(vkBeginCommandBuffer(cb, &be));
        VkImageMemoryBarrier ib[2];
        for (int i = 0; i < 2; i++)
            ib[i] = (VkImageMemoryBarrier){ VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_MEMORY_WRITE_BIT,
                .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
                .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = img[i], .subresourceRange = all };
        vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 0, NULL, 0, NULL, 2, ib);
        VkClearColorValue zero = { .float32 = { 0, 0, 0, 0 } };
        vkCmdClearColorImage(cb, img[0], VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &all);
        BARRIER();
        for (uint32_t i = 0; i < count; i++) {
            uint32_t c = colour(i), at = i % (DIM * DIM);
            VkRenderingAttachmentInfo at0 = { VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
                .loadOp = VK_ATTACHMENT_LOAD_OP_LOAD, .storeOp = VK_ATTACHMENT_STORE_OP_STORE };
            VkRenderingInfo ri = { VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = { { 0, 0 }, { DIM, DIM } }, .layerCount = 1,
                .colorAttachmentCount = 1, .pColorAttachments = &at0 };
            vkCmdBeginRendering(cb, &ri);
            VkClearAttachment cl = { VK_IMAGE_ASPECT_COLOR_BIT, 0, { .color = { .float32 = { (c & 255) / 255.0f, (c >> 8 & 255) / 255.0f, (c >> 16 & 255) / 255.0f, 1 } } } };
            VkClearRect rc = { { { (int32_t)(at % DIM), (int32_t)(at / DIM) }, { 1, 1 } }, 0, 1 };
            vkCmdClearAttachments(cb, 1, &cl, 1, &rc);
            vkCmdEndRendering(cb);
            BARRIER();
            if (i % 100 == 99) {
                VkImageCopy cp = { { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, { 0, 0, 0 }, { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, { 0, 0, 0 }, { DIM, DIM, 1 } };
                vkCmdCopyImage(cb, img[0], VK_IMAGE_LAYOUT_GENERAL, img[1], VK_IMAGE_LAYOUT_GENERAL, 1, &cp);
                BARRIER();
                vkCmdCopyImage(cb, img[1], VK_IMAGE_LAYOUT_GENERAL, img[0], VK_IMAGE_LAYOUT_GENERAL, 1, &cp);
                BARRIER();
            }
        }
        VkBufferImageCopy bc = { .imageSubresource = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, .imageExtent = { DIM, DIM, 1 } };
        vkCmdCopyImageToBuffer(cb, img[0], VK_IMAGE_LAYOUT_GENERAL, buf, 1, &bc);
        BARRIER();
        OK(vkEndCommandBuffer(cb));
        VkSubmitInfo si = { VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb };
        OK(vkQueueSubmit(q, 1, &si, fence));
        OK(vkWaitForFences(dev, 1, &fence, VK_TRUE, 30ull * 1000000000ull));
        uint32_t bad = 0;
        for (uint32_t p = 0; p < DIM * DIM; p++) {
            uint32_t want = p < count ? colour(p + (count - 1 - p) / (DIM * DIM) * (DIM * DIM)) : 0;
            if (px[p] != want && bad++ < 4) printf("pixel %u is %08x, not %08x\n", p, px[p], want);
        }
        if (bad) { printf("FAIL: %u passes in one command buffer: %u pixels wrong\n", count, bad); return 1; }
        printf("%u passes in one command buffer: every pixel right (%s)\n", count, props.deviceName);
        OK(vkResetFences(dev, 1, &fence));
        OK(vkResetCommandBuffer(cb, 0));
    }
    vkDeviceWaitIdle(dev);
    vkDestroyDevice(dev, NULL);
    vkDestroyInstance(inst, NULL);
    printf("PASS\n");
    return 0;
}
