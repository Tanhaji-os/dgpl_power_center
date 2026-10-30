# 🌪️ HP WMI Dual Fan & ACPI Platform Profile Kernel Module Patch

**Target Board**: HP Victus 15 Gaming Laptop (`Victus by HP Gaming Laptop 15-fb1xxx`)  
**Motherboard DMI ID**: `8C30`  
**Kernel Target**: `Linux 6.18.55-1-lts` (and compatible LTS/mainline kernels)  
**Corporate Authority**: Durbhasi Gurukulam Private Limited (DGPL)  

---

## 🎯 Purpose
Upstream Linux `drivers/platform/x86/hp/hp-wmi.c` includes DMI board entries for older Victus models (`8BD4`, `8BD5`, `8C99`, `8C9C`), but omits board `8C30`.
Without `8C30`, the kernel driver does not initialize `victus_s_board_params`, leaving:
1. `/sys/firmware/acpi/platform_profile` uninstantiated.
2. Dual fan manual PWM control nodes (`pwm1`, `pwm2`, `pwm1_enable`) uninstantiated.
3. Dual fan RPM telemetry nodes (`fan1_input`, `fan2_input`) uninstantiated.

---

## 🛠️ Changes Implemented
1. Added missing kernel header define:
   ```c
   #ifndef ACPI_AC_CLASS
   #define ACPI_AC_CLASS "ac_adapter"
   #endif
   ```
2. Added DMI board match entry for `8C30`:
   ```c
   {
       .matches = { DMI_MATCH(DMI_BOARD_NAME, "8C30") },
       .driver_data = (void *)&victus_s_board_params,
   },
   ```

---

## 🚀 Build & Installation Instructions
```bash
cd /save_data/projects/op_llm_run/drivers/hp-wmi-patch
make
zstd -f hp-wmi.ko
sudo mkdir -p /usr/lib/modules/$(uname -r)/updates
sudo cp hp-wmi.ko.zst /usr/lib/modules/$(uname -r)/updates/
sudo depmod -a
sudo modprobe -r hp-wmi
sudo modprobe hp-wmi
```

---

## 🔍 Verification
Check module source:
```bash
modinfo hp_wmi | grep filename
# Expected: /lib/modules/6.18.55-1-lts/updates/hp-wmi.ko.zst
```

Check unlocked sysfs endpoints:
```bash
cat /sys/devices/platform/hp-wmi/hwmon/hwmon*/fan1_input   # CPU Fan RPM
cat /sys/devices/platform/hp-wmi/hwmon/hwmon*/fan2_input   # GPU Fan RPM
cat /sys/firmware/acpi/platform_profile                    # ACPI Profile (low-power, balanced, performance)
```
