# C.2. 安装必要工具

生成各种格式指南所需的所有工具都可以通过 *netbsd-www*、*netbsd-doc* 与 *netbsd-doc-print* 元软件包安装。*netbsd-doc* 与 *netbsd-www* 两个软件包一起安装生成指南 HTML 版本所需的一切。要能生成 Postscript 与 PDF 等可打印格式，请安装 *netbsd-doc-print* 元软件包。

假设当前的 pkgsrc 树安装在 `/usr/pkgsrc`，可以用以下命令安装所有这些元软件包：

```sh
$ cd /usr/pkgsrc/meta-pkgs/netbsd-www
$ make install
$ cd /usr/pkgsrc/meta-pkgs/netbsd-doc
$ make install
$ cd /usr/pkgsrc/meta-pkgs/netbsd-doc-print
$ make install
```
