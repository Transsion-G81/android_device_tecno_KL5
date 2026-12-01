# wpa_supplicant patches

`0001-...patch` stops MediaTek gen4m from dropping the SAE AKM in
WPA3-only connect requests. Without it, WPA Versions 0x4 makes the driver
reject the BSS (status 16) and WPA3-only Wi-Fi never connects.

Applied by `vendorsetup.sh` on every envsetup. Opt out with
`PATCH_WPA_SUPPLICANT=0`.
