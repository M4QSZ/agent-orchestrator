# Cockpit release checklist

Run **Build & Release Multi-OS** on the intended commit. A branch dispatch builds candidates only. Tag builds stage a draft after all five jobs succeed. Keep that draft unpublished during signing and verification. The auto-version workflow still syncs the desktop version, mobile build numbers and installer manifests.

1. Verify the commit SHA in Actions and download only that run's artifacts to an empty temporary folder. Use a fresh checkout of that SHA for any local build. Never copy a working tree into a release.
2. Check the desktop test logs. Inspect the architectures, verify the signed Mac app in both packages and confirm the IPA targets iPhoneOS. The Mac app uses an ad hoc signature. The IPA requires personal signing.
3. Verify the Android application ID, version, alignment and absence of the debuggable flag with Android Build Tools. Sign the release APK offline with the established release key. Use the same key for updates. Keep the encrypted keystore and password backed up separately. Never include either in the checkout, build output or Actions logs.
4. Verify the APK with `apksigner verify --verbose --print-certs` and compare its SHA-256 certificate fingerprint with the previous signed release. Check `zipalign -c -P 16 4` on the signed output.
5. Set `RELEASE_DENY` to newline-separated builder identifiers, local email addresses and private path fragments for the final local scan. Keep these values outside the repo. Run `python3 -B scripts/release_package.py verify` on the six files below from a Mac. The verifier mounts the DMG read-only. Resolve any findings before publishing.
6. Generate `SHA256SUMS.txt` for exactly these six files. Attach the signed APK and checksum manifest to the draft. Compare every draft asset digest with the local file. Publish only after checking the release notes and tag. Verify the public downloads and run **Verify Windows desktop inspection** with the published tag and Windows SHA-256.

```text
Cockpit-android.apk
Cockpit-iOS.ipa
Cockpit-linux-x86_64.tar.gz
Cockpit-macos-arm64.dmg
Cockpit-macos-arm64.tar.gz
Cockpit-windows-x86_64.zip
```

Retain the signing material. Remove temporary clones, extracted packages and staging directories after verification. Keep user installations and data separate from staging.
