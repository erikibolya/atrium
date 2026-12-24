# Offline test channel

The manifest and `latest.json.sig` were produced with the project Tauri CLI and
a disposable test key. The installer entry signs the 34 bytes in
`../p6_07_test_only/artifact.bin`. No executable or private key is in this fixture.
The hostnames are examples for parsing only. The IPC test serves its own dynamic
manifest exclusively over loopback HTTPS.
