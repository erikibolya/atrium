# Probe the distro policy. If necessary use a user namespace for this process
# tree only; never change AppArmor, sysctls or the isolation flags.
probe=(/usr/bin/bwrap --unshare-all --unshare-user --disable-userns --die-with-parent
       --cap-drop ALL --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib64 /lib64
       -- /usr/bin/true)
scope=()
if ! "${probe[@]}"; then
  scope=(unshare --user --map-current-user)
  if ! "${scope[@]}" "${probe[@]}"; then
    echo "::error::Runner policy prevents isolated bubblewrap execution. Use a runner supporting unprivileged nested user, PID and network namespaces."
    exit 1
  fi
fi
