# 第 33 章 使用 build.sh 交叉编译 NetBSD

NetBSD 使用一个框架 `build.sh` 来构建操作系统内核与整个用户空间，既可以为与主机相同的平台构建，也可以使用交叉编译为不同平台构建。`build.sh` 会负责创建为给定平台构建 NetBSD 所需的所有工具，并让它们可供开发工作直接使用。

本章将展示如何使用 `build.sh` 先创建工具链（包括编译器、汇编器、链接器等），然后在 AMD64 主机上用它为 AArch64 交叉编译 NetBSD 内核与用户空间。虽然原生内核构建见[第 34 章 编译内核](../chap-kernel/README.md)，但构建整个 NetBSD 时通常更推荐使用 `build.sh` 脚本。

开始之前，我们已把源码放在用户主目录的子目录中：`/home/nia/cvs/src`。虽然 `/usr/src` 是 NetBSD 源码的传统位置（如[第 32 章 获取源码](../chap-fetch/README.md)所述），但我们希望以非特权（非 root）用户构建操作系统。

关于 `build.sh` 框架的更详细说明，可以在 Luke Mewburn 与 Matthew Green 的[论文](http://www.mewburn.net/luke/papers/build.sh.pdf)及其 BSDCon 2003 [演讲](http://www.mewburn.net/luke/talks/bsdcon-2003/index.html)中找到，也可参阅 `/usr/src/BUILDING`。
