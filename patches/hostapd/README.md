# patches/hostapd

`0001-hostapd-accept-fresh-SAE-PMK-with-stale-PMKID.patch`

Fixes iPhone WPA3 association failures on the MTK softap stack.

After a successful SAE exchange, hostapd has already derived a fresh PMK and
sets `sm->pmkid`, but it can still reject the following (Re)Association Request
with status 53 (`INVALID_PMKID`) if the client includes an unknown or stale
PMKID. iPhones do this. The patch adds `!sm->pmkid_set` to the rejection
condition so the fresh SAE PMK is accepted instead of failing the connection.

This fixes the remaining WPA3 failure after the WPA2/WPA3 transition mode was
removed.

Applied by `vendorsetup.sh` on every `envsetup.sh` run, once, idempotently.
Opt out with `PATCH_WPA3=0`.

By hand, from `external/wpa_supplicant_8`:

```sh
git apply ../../device/tecno/KL5/patches/hostapd/0001-*.patch
git apply --reverse ../../device/tecno/KL5/patches/hostapd/0001-*.patch
```

Generated against lineage-23.2 with this base file hash:

- `src/ap/wpa_auth_ie.c`
  `e05c56c9f8c8d9f782ec82b27f2d9e7ea06c1bbba070810f4126638dfd59c6f6`

If that file changes, the patch stops applying and `vendorsetup.sh` reports it.
