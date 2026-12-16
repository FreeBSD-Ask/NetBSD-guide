# 第 30 章 使用虚拟化：QEMU 与 NVMM

虚拟机是运行在另一台计算机（“主机”）内部的虚拟计算机（“客户机”）。虚拟机可用于测试、运行不同操作系统、隔离系统的部分组件等。

[nvmm(4)](https://man.netbsd.org/nvmm.4)（NetBSD 虚拟机监控程序）是 NetBSD 原生的虚拟机监控程序。常规使用中，它充当 QEMU 虚拟机软件的“加速器”。它利用 CPU 虚拟化扩展，让 NetBSD 主机上的虚拟机运行得更快。目前要求 CPU 支持 AMD SVM 或 Intel VMX，但将来可能会为其他架构添加更多后端。QEMU 也可以不使用加速器，但性能会显著降低。

NetBSD 支持的其他虚拟机监控程序包括 [Intel HAXM](https://github.com/intel/haxm)（也与 QEMU 配合使用）以及设计相当不同的 [Xen](https://wiki.NetBSD.org/ports/xen/howto/)。

在现代操作系统作为虚拟机客户机运行时，通常希望使用半虚拟化 I/O，而不是让 QEMU 模拟真实硬件设备。在 NetBSD 上，这由 [virtio(4)](https://man.netbsd.org/virtio.4) 驱动支持。
