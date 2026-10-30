# 🌪️ HP WMI Dual Fan & ACPI Platform Profile Kernel Module Patch

**Target Board**: HP Victus 15 Gaming Laptop (`Victus by HP Gaming Laptop 15-fb1xxx`)  
**Motherboard DMI ID**: `8C30`  
**Kernel Target**: `Linux 6.18.55-1-lts` (and compatible mainline kernels)  
**Corporate Authority**: Durbhasi Gurukulam Private Limited (DGPL)  
**Upstream Patch**: `0001-platform-x86-hp-wmi-Add-HP-Victus-15-fb1xxx-board-8C.patch`  

---

## 🎯 Purpose & Upstream Kernel Gap

Upstream Linux kernel driver `drivers/platform/x86/hp/hp-wmi.c` controls platform profiles, thermal limits, and dual active cooling fans on HP Omen and Victus laptops via HP's ACPI WMI BIOS interface (`HPWMI_BIOS_GUID` `5FB7D087-0525-428C-AEE0-AB6307696DAF`).

To determine whether fan control and platform profiles are supported on a given machine, `hp-wmi.c` relies on a static DMI board name whitelist: `hp_wmi_feature_boards[]`.
While previous Victus boards (`8BD4`, `8BD5`, `8C99`, `8C9C`) were present, the 2024 Victus 15 board ID **`8C30`** was omitted.

Without this match:
1. `active_board_params` remains `NULL`.
2. `/sys/firmware/acpi/platform_profile` is never instantiated.
3. Dual fan PWM manual speed control nodes (`pwm1`, `pwm2`, `pwm1_enable`) are withheld.
4. Dual fan RPM telemetry nodes (`fan1_input`, `fan2_input`) are completely omitted.

---

## 🔬 Hardware Architecture & Embedded Controller (EC) Details

### 1. Dual Fan Configuration
The Victus 15 (`15-fb1xxx`) motherboard incorporates two independent centrifugal blower fans:
- **Fan 1 (hwmon `fan1_input`, `pwm1`)**: AMD Ryzen CPU heatsink blower.
- **Fan 2 (hwmon `fan2_input`, `pwm2`)**: NVIDIA GeForce RTX discrete GPU blower.

### 2. WMI Query Codes & Data Structures
- **Fan Table Query**: `HPWMI_VICTUS_S_GET_FAN_TABLE` (`0x2D`).
- **Fan Count**: Fetched via `hp_wmi_get_fan_count_userdefined()`.
- **Fan Table Structure**:
  ```c
  struct victus_s_fan_table {
      struct victus_s_fan_table_header header;
      struct victus_s_fan_table_entry entries[];
  };
  ```
  Returns acoustic dB ratings and calibrated RPM limits for both fans (`min_rpm` to `max_rpm`).

### 3. PWM Control Modes (`pwm1_enable`)
- `0`: **Max Turbo Boost** (Forces 100% full fan RPM override, bypassing temperature curves).
- `1`: **Manual PWM Control** (User sets desired duty cycle 0–255 via `pwm1` and `pwm2`).
- `2`: **Smart Auto (BIOS Curve)** (Autonomous hardware EC thermal management based on junction temperatures).

### 4. Embedded Controller (EC) Watchdog Reset
The HP EC firmware includes a safety watchdog timer. If manual PWM mode (`pwm1_enable = 1`) is enabled, the EC expects periodic command refreshes. If no updates are written within ~90–120 seconds, the EC automatically reverts fan control to the internal BIOS auto curve (`mode 2`) to protect against userland daemon crashes.
The kernel driver handles this via a delayed workqueue:
```c
schedule_delayed_work(&priv->fan_pwm_work, msecs_to_jiffies(90000));
```

---

## 🛠️ Out-of-Tree Patch Implementation

### 1. Header Compatibility Fix
In recent Linux kernel header packages, `ACPI_AC_CLASS` is defined in internal driver headers (`acpi/ac.c`) rather than exported public headers (`linux/acpi.h`). For out-of-tree builds, the define is injected:
```c
#ifndef ACPI_AC_CLASS
#define ACPI_AC_CLASS "ac_adapter"
#endif
```

### 2. DMI Board Registration
```c
static const struct dmi_system_id hp_wmi_feature_boards[] = {
    ...
    {
        .matches = { DMI_MATCH(DMI_BOARD_NAME, "8BD5") },
        .driver_data = (void *)&victus_s_board_params,
    },
    {
        .matches = { DMI_MATCH(DMI_BOARD_NAME, "8C30") },
        .driver_data = (void *)&victus_s_board_params,
    },
    ...
};
```

---

## 🚀 Build, Install & Persistence

```bash
# 1. Compile out-of-tree module
cd /save_data/projects/op_llm_run/drivers/hp-wmi-patch
make

# 2. Compress with zstd
zstd -f hp-wmi.ko

# 3. Deploy to kernel updates directory (takes precedence over /kernel/drivers/)
sudo mkdir -p /usr/lib/modules/$(uname -r)/updates
sudo cp hp-wmi.ko.zst /usr/lib/modules/$(uname -r)/updates/

# 4. Update module dependency map
sudo depmod -a

# 5. Reload driver
sudo modprobe -r hp-wmi
sudo modprobe hp-wmi
```

---

## 🔍 Live Verification & Telemetry

```bash
# Verify patched module is active:
modinfo hp_wmi | grep filename
# -> /lib/modules/6.18.55-1-lts/updates/hp-wmi.ko.zst

# Read CPU Fan RPM:
cat /sys/devices/platform/hp-wmi/hwmon/hwmon*/fan1_input

# Read GPU Fan RPM:
cat /sys/devices/platform/hp-wmi/hwmon/hwmon*/fan2_input

# Read active ACPI platform profile:
cat /sys/firmware/acpi/platform_profile
# -> balanced
```

---

## 🤝 Upstream Contribution

To submit this patch upstream to Linux kernel maintainers:
See [`docs/UPSTREAM_KERNEL_CONTRIBUTION_GUIDE.md`](file:///save_data/projects/op_llm_run/docs/UPSTREAM_KERNEL_CONTRIBUTION_GUIDE.md) and [`0001-platform-x86-hp-wmi-Add-HP-Victus-15-fb1xxx-board-8C.patch`](file:///save_data/projects/op_llm_run/drivers/hp-wmi-patch/0001-platform-x86-hp-wmi-Add-HP-Victus-15-fb1xxx-board-8C.patch).
