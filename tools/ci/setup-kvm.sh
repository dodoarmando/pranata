#!/usr/bin/env bash
# Prepares a GitHub-hosted Ubuntu runner for infra/test/vm.sh: installs QEMU and
# cloud-localds, and lets the runner's user write to /dev/kvm.
# Run it as the runner user; it uses sudo for the system parts.
set -euo pipefail

sudo apt-get update -qq
sudo apt-get install -y -qq --no-install-recommends qemu-system-x86 qemu-utils cloud-image-utils >/dev/null

if [ ! -e /dev/kvm ]; then
    echo "setup-kvm: this runner has no /dev/kvm" >&2
    exit 1
fi
# Only root and the group kvm may use the device. A udev rule rather than chmod,
# because udev sets the mode again at every event of the device.
echo 'KERNEL=="kvm", MODE="0666"' | sudo tee /etc/udev/rules.d/99-kvm.rules >/dev/null
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=kvm --settle
if [ ! -w /dev/kvm ]; then
    echo "setup-kvm: $(id -un) still cannot write to /dev/kvm: $(ls -l /dev/kvm)" >&2
    exit 1
fi
qemu-system-x86_64 --version
