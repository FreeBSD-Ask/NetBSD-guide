# C.3. 使用工具

本节概述如何将指南从 XML 编译为以下目标格式：*html*、*html-split*、*ascii*、*ps* 与 *pdf*。创建所有格式是默认行为。要生成上述任何输出格式，请以格式作为参数运行 `make`。

让我们看几个示例。

在查看上述任何格式生成的输出之前，必须先确保 XML 结构的完整性。可以通过运行 `make lint` 完成：

```sh
$ cd htdocs/docs/guide/en
$ make lint
```

修复可能遇到的任何错误。处理指南内容时，你可能想生成 HTML 版本以便校对查看：

```sh
$ cd htdocs/docs/guide/en
$ make html-split
```

之后，也请更新指南的 Postscript 与 PDF 版本。命令是：

```sh
$ cd htdocs/docs/guide/en
$ make pdf
```

提交生成的文件之前，请确保先提交 XML 文件，然后重新生成所有格式，即过程大致如下：

```sh
$ cd htdocs/docs/guide/en
$ cvs commit *.xml
$
$ make lint
$ make
$ make install-doc
$
$ cd ..
$ cvs commit en download 
```

不带参数运行 `make` 时，将重新生成所有格式。这是为 NetBSD.org 网站构建指南的默认方式。
