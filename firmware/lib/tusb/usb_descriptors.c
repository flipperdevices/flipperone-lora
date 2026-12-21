/*
 * The MIT License (MIT)
 *
 * Copyright (c) 2019 Ha Thach (tinyusb.org)
 * Copyright (c) 2021 Peter Lawrence
 * Copyright (c) 2022 Raspberry Pi Ltd
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in
 * all copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
 * THE SOFTWARE.
 *
 */

#include <tusb.h>
#include "pico/unique_id.h"

// TODO: replace with a registered VID/PID pair
#define USB_VID 0x37c1
#define USB_PID 0xF132
#define USB_BCD 0x0100

//--------------------------------------------------------------------+
// Device Descriptors
//--------------------------------------------------------------------+
tusb_desc_device_t const desc_device = {
    .bLength = sizeof(tusb_desc_device_t),
    .bDescriptorType = TUSB_DESC_DEVICE,
    .bcdUSB = 0x0200,
    .bDeviceClass = 0x00, // Each interface specifies its own
    .bDeviceSubClass = 0x00, // Each interface specifies its own
    .bDeviceProtocol = 0x00,
    .bMaxPacketSize0 = CFG_TUD_ENDPOINT0_SIZE,

    .idVendor = USB_VID,
    .idProduct = USB_PID,
    .bcdDevice = USB_BCD,
    .iManufacturer = 0x01,
    .iProduct = 0x02,
    .iSerialNumber = 0x03,
    .bNumConfigurations = 0x01};

// Invoked when received GET DEVICE DESCRIPTOR
// Application return pointer to descriptor
uint8_t const* tud_descriptor_device_cb(void) {
    return (uint8_t const*)&desc_device;
}

//--------------------------------------------------------------------+
// Configuration Descriptor
//--------------------------------------------------------------------+

enum {
    ITF_NUM_CDC0_COM,
    ITF_NUM_CDC0_DATA,
#if (CFG_TUD_CDC >= 2)
    ITF_NUM_CDC1_COM,
    ITF_NUM_CDC1_DATA,
#endif
#if (CFG_TUD_CDC >= 3)
    ITF_NUM_CDC2_COM,
    ITF_NUM_CDC2_DATA,
#endif
    ITF_NUM_TOTAL
};

#define CDC0_NOTIFICATION_EP_NUM 0x81
#define CDC0_DATA_OUT_EP_NUM     0x02
#define CDC0_DATA_IN_EP_NUM      0x83

#if (CFG_TUD_CDC >= 2)
#define CDC1_NOTIFICATION_EP_NUM 0x84
#define CDC1_DATA_OUT_EP_NUM     0x05
#define CDC1_DATA_IN_EP_NUM      0x86
#endif

#if (CFG_TUD_CDC >= 3)
#define CDC2_NOTIFICATION_EP_NUM 0x87
#define CDC2_DATA_OUT_EP_NUM     0x08
#define CDC2_DATA_IN_EP_NUM      0x89
#endif

#define CONFIG_TOTAL_LEN (TUD_CONFIG_DESC_LEN + TUD_CDC_DESC_LEN * CFG_TUD_CDC)

/* Same layout as TinyUSB's TUD_CDC_DESCRIPTOR, but with a string index on
 * the CDC Data interface and on the Interface Association (iFunction) as
 * well, so every CDC interface is named in the USB descriptors. */
#define CDC_DESCRIPTOR_WITH_NAMES(_itfnum, _stridx, _data_stridx, _ep_notif, _ep_notif_size, _epout, _epin, _epsize) \
    8, TUSB_DESC_INTERFACE_ASSOCIATION, _itfnum, 2, TUSB_CLASS_CDC, \
    CDC_COMM_SUBCLASS_ABSTRACT_CONTROL_MODEL, CDC_COMM_PROTOCOL_NONE, _stridx, \
    9, TUSB_DESC_INTERFACE, _itfnum, 0, 1, TUSB_CLASS_CDC, \
    CDC_COMM_SUBCLASS_ABSTRACT_CONTROL_MODEL, CDC_COMM_PROTOCOL_NONE, _stridx, \
    5, TUSB_DESC_CS_INTERFACE, CDC_FUNC_DESC_HEADER, U16_TO_U8S_LE(0x0120), \
    5, TUSB_DESC_CS_INTERFACE, CDC_FUNC_DESC_CALL_MANAGEMENT, 0, (uint8_t)((_itfnum) + 1), \
    4, TUSB_DESC_CS_INTERFACE, CDC_FUNC_DESC_ABSTRACT_CONTROL_MANAGEMENT, 6, \
    5, TUSB_DESC_CS_INTERFACE, CDC_FUNC_DESC_UNION, _itfnum, (uint8_t)((_itfnum) + 1), \
    7, TUSB_DESC_ENDPOINT, _ep_notif, TUSB_XFER_INTERRUPT, U16_TO_U8S_LE(_ep_notif_size), 16, \
    9, TUSB_DESC_INTERFACE, (uint8_t)((_itfnum) + 1), 0, 2, TUSB_CLASS_CDC_DATA, 0, 0, _data_stridx, \
    7, TUSB_DESC_ENDPOINT, _epout, TUSB_XFER_BULK, U16_TO_U8S_LE(_epsize), 0, \
    7, TUSB_DESC_ENDPOINT, _epin, TUSB_XFER_BULK, U16_TO_U8S_LE(_epsize), 0

uint8_t const desc_configuration[] = {
    TUD_CONFIG_DESCRIPTOR(1, ITF_NUM_TOTAL, 0, CONFIG_TOTAL_LEN, 0, 100),
    // Interface 0 + 1: protobuf RPC port
    CDC_DESCRIPTOR_WITH_NAMES(
        ITF_NUM_CDC0_COM, 4, 7, CDC0_NOTIFICATION_EP_NUM, 64, CDC0_DATA_OUT_EP_NUM, CDC0_DATA_IN_EP_NUM, 64),
#if (CFG_TUD_CDC >= 2)
    // Interface 2 + 3: CLI debug port
    CDC_DESCRIPTOR_WITH_NAMES(
        ITF_NUM_CDC1_COM, 5, 8, CDC1_NOTIFICATION_EP_NUM, 64, CDC1_DATA_OUT_EP_NUM, CDC1_DATA_IN_EP_NUM, 64),
#endif
#if (CFG_TUD_CDC >= 3)
    // Interface 4 + 5: mesh companion console
    CDC_DESCRIPTOR_WITH_NAMES(
        ITF_NUM_CDC2_COM, 6, 9, CDC2_NOTIFICATION_EP_NUM, 64, CDC2_DATA_OUT_EP_NUM, CDC2_DATA_IN_EP_NUM, 64),
#endif
};

// Invoked when received GET CONFIGURATION DESCRIPTOR
// Application return pointer to descriptor
// Descriptor contents must exist long enough for transfer to complete
uint8_t const* tud_descriptor_configuration_cb(uint8_t index) {
    (void)index; // for multiple configurations
    return desc_configuration;
}

//--------------------------------------------------------------------+
// String Descriptors
//--------------------------------------------------------------------+

#define PRODUCT_NAME "FlipperOne Radio Modem"
static char usbd_product_str[] = PRODUCT_NAME " 00112233445566778899";
static char* usbd_product_sn_pointer = usbd_product_str + sizeof(PRODUCT_NAME);

// array of pointer to string descriptors
char const* usbd_desc_str[] = {
    (const char[]){0x09, 0x04}, // 0: is supported language is English (0x0409)
    "Flipper FZCO", // 1: Manufacturer
    usbd_product_str, // 2: Product
    "flip_one_radio", // 3: Serials will use unique ID if possible
    "Radio Modem RPC", // 4: Interface descriptor for CDC0 (protobuf RPC)
    "Radio Modem CLI", // 5: Interface descriptor for CDC1 (CLI)
    "Mesh Console", // 6: Interface descriptor for CDC2 (mesh companion)
    "Radio Modem RPC Data", // 7: CDC0 data interface
    "Radio Modem CLI Data", // 8: CDC1 data interface
    "Mesh Console Data", // 9: CDC2 data interface
};

const uint16_t* tud_descriptor_string_cb(uint8_t index, __unused uint16_t langid) {
#ifndef USBD_DESC_STR_MAX
#define USBD_DESC_STR_MAX (64)
#elif USBD_DESC_STR_MAX > 127
#error USBD_DESC_STR_MAX too high (max is 127).
#elif USBD_DESC_STR_MAX < 17
#error USBD_DESC_STR_MAX too low (min is 17).
#endif
    static uint16_t desc_str[USBD_DESC_STR_MAX];

    // Assign the SN using the unique flash id
    if(usbd_product_str[sizeof(PRODUCT_NAME)] == '0') {
        pico_get_unique_board_id_string(usbd_product_sn_pointer, sizeof(usbd_product_str) - sizeof(PRODUCT_NAME) - 1);
    }

    uint8_t len;
    if(index == 0) {
        memcpy(&desc_str[1], usbd_desc_str[0], 2);
        len = 1;
    } else {
        if(index >= sizeof(usbd_desc_str) / sizeof(usbd_desc_str[0])) {
            return NULL;
        }
        const char* str = usbd_desc_str[index];
        for(len = 0; len < USBD_DESC_STR_MAX - 1 && str[len]; ++len) {
            desc_str[1 + len] = str[len];
        }
    }

    // first byte is length (including header), second byte is string type
    desc_str[0] = (uint16_t)((TUSB_DESC_STRING << 8) | (2 * len + 2));

    return desc_str;
}
