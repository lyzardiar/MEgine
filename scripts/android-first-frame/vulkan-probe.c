#include <android/log.h>
#include <android/native_window_jni.h>
#include <jni.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#define VK_USE_PLATFORM_ANDROID_KHR
#include <vulkan/vulkan.h>

#define LOG(...) __android_log_print(ANDROID_LOG_INFO, "VulkanFrameProbe", __VA_ARGS__)
#define VK_CHECK(call) do { VkResult result = (call); LOG("%s = %d", #call, result); if (result < 0) goto done; } while (0)

JNIEXPORT void JNICALL Java_com_mengine_vkprobe_VulkanProbeActivity_runProbe(JNIEnv *env, jclass activity, jobject surface, jstring mode) {
    (void)activity;
    const char *choice = mode ? (*env)->GetStringUTFChars(env, mode, NULL) : NULL;
    const bool bare = choice && !strcmp(choice, "bare");
    const bool timeline = choice && (!strcmp(choice, "timeline") || !strcmp(choice, "timeline-padded"));
    const bool padded = choice && !strcmp(choice, "timeline-padded");
    LOG("mode=%s", choice ? choice : "binary");
    if (choice) (*env)->ReleaseStringUTFChars(env, mode, choice);
    const uint64_t timeout = 3000000000;
    ANativeWindow *window = ANativeWindow_fromSurface(env, surface);
    VkInstance instance = VK_NULL_HANDLE;
    VkSurfaceKHR target = VK_NULL_HANDLE;
    VkDevice device = VK_NULL_HANDLE;
    VkSwapchainKHR swapchain = VK_NULL_HANDLE;
    VkCommandPool pool = VK_NULL_HANDLE;
    VkSemaphore acquire = VK_NULL_HANDLE, present = VK_NULL_HANDLE, relay = VK_NULL_HANDLE, progress = VK_NULL_HANDLE;
    VkFence fence = VK_NULL_HANDLE;
    VkSurfaceFormatKHR *formats = NULL;
    VkQueueFamilyProperties *families = NULL;
    VkPhysicalDevice *devices = NULL;
    VkImage *images = NULL;
    bool idle = true, complete = false;
    if (!window) goto done;

    const VkApplicationInfo app = { .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .pApplicationName = "MEgine Vulkan Probe", .apiVersion = VK_API_VERSION_1_2 };
    const char *instance_extensions[] = { VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_ANDROID_SURFACE_EXTENSION_NAME };
    const VkInstanceCreateInfo instance_info = { .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app,
        .enabledExtensionCount = bare ? 0 : 2, .ppEnabledExtensionNames = instance_extensions };
    VK_CHECK(vkCreateInstance(&instance_info, NULL, &instance));
    if (!bare) {
        const VkAndroidSurfaceCreateInfoKHR surface_info = { .sType = VK_STRUCTURE_TYPE_ANDROID_SURFACE_CREATE_INFO_KHR, .window = window };
        VK_CHECK(vkCreateAndroidSurfaceKHR(instance, &surface_info, NULL, &target));
    }
    uint32_t count = 0;
    VK_CHECK(vkEnumeratePhysicalDevices(instance, &count, NULL));
    if (!count || !(devices = calloc(count, sizeof(*devices)))) goto done;
    VK_CHECK(vkEnumeratePhysicalDevices(instance, &count, devices));
    VkPhysicalDevice physical = devices[0];
    VkPhysicalDeviceDriverProperties driver = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES };
    VkPhysicalDeviceProperties2 props = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver };
    PFN_vkGetPhysicalDeviceProperties2 get_properties = (PFN_vkGetPhysicalDeviceProperties2)vkGetInstanceProcAddr(instance, "vkGetPhysicalDeviceProperties2");
    if (!get_properties) goto done;
    get_properties(physical, &props);
    LOG("device=%s vendor=0x%x device_id=0x%x api=%u driver_version=%u driver_id=%d driver_name=%s driver_info=%s", props.properties.deviceName,
        props.properties.vendorID, props.properties.deviceID, props.properties.apiVersion, props.properties.driverVersion, driver.driverID, driver.driverName, driver.driverInfo);
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, NULL);
    if (!count || !(families = calloc(count, sizeof(*families)))) goto done;
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, families);
    uint32_t family = 0;
    for (; family < count; ++family) {
        if (!(families[family].queueFlags & VK_QUEUE_GRAPHICS_BIT)) continue;
        VkBool32 supported = VK_TRUE;
        if (!bare) VK_CHECK(vkGetPhysicalDeviceSurfaceSupportKHR(physical, family, target, &supported));
        if (supported) break;
    }
    if (family == count) goto done;

    const float priority = 1.0f;
    const VkDeviceQueueCreateInfo queue_info = { .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family,
        .queueCount = 1, .pQueuePriorities = &priority };
    VkPhysicalDeviceTimelineSemaphoreFeatures timeline_feature = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES };
    if (timeline) {
        VkPhysicalDeviceFeatures2 features = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &timeline_feature };
        PFN_vkGetPhysicalDeviceFeatures2 get_features = (PFN_vkGetPhysicalDeviceFeatures2)vkGetInstanceProcAddr(instance, "vkGetPhysicalDeviceFeatures2");
        if (!get_features) goto done;
        get_features(physical, &features);
        LOG("timelineSemaphore=%u", timeline_feature.timelineSemaphore);
        if (!timeline_feature.timelineSemaphore) goto done;
    }
    const char *device_extensions[] = { VK_KHR_SWAPCHAIN_EXTENSION_NAME };
    const VkDeviceCreateInfo device_info = { .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = timeline ? &timeline_feature : NULL,
        .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = bare ? 0 : 1, .ppEnabledExtensionNames = device_extensions };
    VK_CHECK(vkCreateDevice(physical, &device_info, NULL, &device));
    VkQueue queue;
    vkGetDeviceQueue(device, family, 0, &queue);
    if (!timeline) {
        const VkFenceCreateInfo fence_info = { .sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
        VK_CHECK(vkCreateFence(device, &fence_info, NULL, &fence));
    }

    uint32_t index = 0;
    VkCommandBuffer commands;
    const VkCommandPoolCreateInfo pool_info = { .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family };
    VK_CHECK(vkCreateCommandPool(device, &pool_info, NULL, &pool));
    const VkCommandBufferAllocateInfo allocate = { .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1 };
    VK_CHECK(vkAllocateCommandBuffers(device, &allocate, &commands));
    const VkCommandBufferBeginInfo begin = { .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT };
    VK_CHECK(vkBeginCommandBuffer(commands, &begin));
    if (!bare) {
        VkSurfaceCapabilitiesKHR caps;
        VK_CHECK(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(physical, target, &caps));
        VK_CHECK(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, target, &count, NULL));
        if (!count || !(formats = calloc(count, sizeof(*formats)))) goto done;
        VK_CHECK(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, target, &count, formats));
        if (!(caps.supportedUsageFlags & VK_IMAGE_USAGE_TRANSFER_DST_BIT)) { LOG("surface transfer destination unsupported"); goto done; }
        VkExtent2D extent = caps.currentExtent;
        if (extent.width == UINT32_MAX) extent = (VkExtent2D){ (uint32_t)ANativeWindow_getWidth(window), (uint32_t)ANativeWindow_getHeight(window) };
        const VkCompositeAlphaFlagBitsKHR alpha = caps.supportedCompositeAlpha & VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR
            ? VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR : (caps.supportedCompositeAlpha & -caps.supportedCompositeAlpha);
        uint32_t image_count = caps.minImageCount > 3 ? caps.minImageCount : 3;
        if (caps.maxImageCount && image_count > caps.maxImageCount) image_count = caps.maxImageCount;
        const VkSwapchainCreateInfoKHR swapchain_info = { .sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = target,
            .minImageCount = image_count, .imageFormat = formats[0].format, .imageColorSpace = formats[0].colorSpace, .imageExtent = extent,
            .imageArrayLayers = 1, .imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT, .imageSharingMode = VK_SHARING_MODE_EXCLUSIVE,
            .preTransform = caps.currentTransform, .compositeAlpha = alpha, .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = VK_TRUE };
        VK_CHECK(vkCreateSwapchainKHR(device, &swapchain_info, NULL, &swapchain));
        VK_CHECK(vkGetSwapchainImagesKHR(device, swapchain, &count, NULL));
        if (!count || !(images = calloc(count, sizeof(*images)))) goto done;
        VK_CHECK(vkGetSwapchainImagesKHR(device, swapchain, &count, images));
        const VkSemaphoreCreateInfo binary_info = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO };
        VK_CHECK(vkCreateSemaphore(device, &binary_info, NULL, &acquire));
        VK_CHECK(vkCreateSemaphore(device, &binary_info, NULL, &present));
        VK_CHECK(vkCreateSemaphore(device, &binary_info, NULL, &relay));
        if (timeline) {
            const VkSemaphoreTypeCreateInfo type = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, .semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE };
            const VkSemaphoreCreateInfo info = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = &type };
            VK_CHECK(vkCreateSemaphore(device, &info, NULL, &progress));
        }
        LOG("acquire enter");
        VkResult acquired = vkAcquireNextImageKHR(device, swapchain, timeout, acquire, VK_NULL_HANDLE, &index);
        LOG("acquire result=%d", acquired);
        if (acquired != VK_SUCCESS && acquired != VK_SUBOPTIMAL_KHR) goto done;

        const VkImageSubresourceRange subresource = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 };
        VkImageMemoryBarrier barrier = { .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
            .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED, .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = images[index], .subresourceRange = subresource };
        vkCmdPipelineBarrier(commands, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &barrier);
        const VkClearColorValue color = { .float32 = { 0.1f, 0.65f, 0.2f, 1.0f } };
        vkCmdClearColorImage(commands, images[index], VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &color, 1, &subresource);
        barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
        barrier.dstAccessMask = 0;
        barrier.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
        barrier.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
        vkCmdPipelineBarrier(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, NULL, 0, NULL, 1, &barrier);
    }
    VK_CHECK(vkEndCommandBuffer(commands));

    const VkPipelineStageFlags stage = VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT;
    const VkSemaphore signals[] = { present, relay, progress };
    const uint64_t signal_values[] = { UINT64_MAX, UINT64_MAX, 1 }, wait_value = UINT64_MAX;
    // The acquire semaphore is binary. Padding its unused value isolates the driver's handling of the mixed submit.
    const VkTimelineSemaphoreSubmitInfo timeline_submit = { .sType = VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
        .waitSemaphoreValueCount = padded ? 1 : 0, .pWaitSemaphoreValues = padded ? &wait_value : NULL,
        .signalSemaphoreValueCount = 3, .pSignalSemaphoreValues = signal_values };
    const VkSubmitInfo submit = { .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .pNext = timeline ? &timeline_submit : NULL, .waitSemaphoreCount = bare ? 0 : 1,
        .pWaitSemaphores = &acquire, .pWaitDstStageMask = &stage, .commandBufferCount = 1, .pCommandBuffers = &commands,
        .signalSemaphoreCount = bare ? 0 : timeline ? 3 : 2, .pSignalSemaphores = signals };
    LOG("submit enter");
    VK_CHECK(vkQueueSubmit(queue, 1, &submit, fence));
    idle = false;
    if (!bare) {
        const VkPresentInfoKHR present_info = { .sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .waitSemaphoreCount = 1,
            .pWaitSemaphores = &present, .swapchainCount = 1, .pSwapchains = &swapchain, .pImageIndices = &index };
        LOG("present enter");
        VK_CHECK(vkQueuePresentKHR(queue, &present_info));
    }
    if (timeline) {
        const uint64_t value = 1;
        const VkSemaphoreWaitInfo wait = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO, .semaphoreCount = 1,
            .pSemaphores = &progress, .pValues = &value };
        PFN_vkWaitSemaphores wait_semaphores = (PFN_vkWaitSemaphores)vkGetDeviceProcAddr(device, "vkWaitSemaphores");
        if (!wait_semaphores) goto done;
        VkResult waited = wait_semaphores(device, &wait, timeout);
        LOG("timeline wait result=%d", waited);
        if (waited != VK_SUCCESS) goto done;
    } else {
        VkResult waited = vkWaitForFences(device, 1, &fence, VK_TRUE, timeout);
        LOG("fence wait result=%d", waited);
        if (waited != VK_SUCCESS) goto done;
    }
    VK_CHECK(vkQueueWaitIdle(queue));
    idle = true;
    complete = true;

done:
    // A timed-out submission can still own these objects. Leave them to process exit in that case.
    if (device && idle) {
        vkDestroyFence(device, fence, NULL);
        vkDestroySemaphore(device, progress, NULL);
        vkDestroySemaphore(device, relay, NULL);
        vkDestroySemaphore(device, present, NULL);
        vkDestroySemaphore(device, acquire, NULL);
        vkDestroyCommandPool(device, pool, NULL);
        if (swapchain) vkDestroySwapchainKHR(device, swapchain, NULL);
        vkDestroyDevice(device, NULL);
    }
    if (idle) {
        if (target) vkDestroySurfaceKHR(instance, target, NULL);
        if (instance) vkDestroyInstance(instance, NULL);
        if (window) ANativeWindow_release(window);
    }
    free(images);
    free(formats);
    free(families);
    free(devices);
    LOG("%s", complete ? "complete" : "stopped");
}
