# patches/wifi

`0001-Wifi-force-WPA3-SAE-only-softap.patch`

Re-enables WPA3-SAE hotspot without using WPA2/WPA3 transition mode.

Changes:

- `WifiApConfigStore`: default and auto-upgraded secure softap configs use
  `SECURITY_TYPE_WPA3_SAE` instead of `SECURITY_TYPE_WPA3_SAE_TRANSITION`.
- `HostapdHalAidlImp` / `HostapdHalHidlImp`: existing transition-mode configs are
  passed to hostapd as `WPA3_SAE`.

Reason: the MTK softap stack rejects some Apple clients in WPA2/WPA3 transition
mode with status 53 (`INVALID_PMKID`). SAE-only avoids the mixed PSK/SAE PMKID
path while keeping WPA3 enabled.

Applied by `vendorsetup.sh` on every `envsetup.sh` run, once, idempotently.
Opt out with `PATCH_WPA3=0`.

By hand, from `packages/modules/Wifi`:

```sh
git apply ../../device/tecno/KL5/patches/wifi/0001-*.patch
git apply --reverse ../../device/tecno/KL5/patches/wifi/0001-*.patch
```

Generated against lineage-23.2 with these base file hashes:

- `service/java/com/android/server/wifi/WifiApConfigStore.java`
  `ea89f984a17380567267da98d5528a8492eba656e47d710239956f8aa736c387`
- `service/java/com/android/server/wifi/HostapdHalAidlImp.java`
  `4da62b6c31d21919ac720fd2f5d89b92a49610210ae503404a3ef2d6bbf6ade7`
- `service/java/com/android/server/wifi/HostapdHalHidlImp.java`
  `11e3d8cccd7f23311a9b1b7ffc6d427ad18c07e0c02de06fc236bbd164bd49ce`

If those files change, the patch stops applying and `vendorsetup.sh` reports it.
