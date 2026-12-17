# A.2. 指南历史

本指南最初是 NetBSD 指南原作者 Federico Lupi 主要为自己写的一些零散笔记。当他意识到这些笔记对其他 NetBSD 用户可能有用时，便开始收集它们，并使用 groff 格式化工具创建了指南的第一个版本。为了“轻松”获得更多种类的输出格式（例如 HTML 与 PostScript/PDF），他犯了改用 SGML/DocBook 的“错误”，这也是当前源码格式。后来 NetBSD 项目及其开发者接手维护；再后来，由于工具更好、你对定制化了解稍多，格式改为 XML/DocBook。

以下开源工具用于编写和格式化本指南：

- NetBSD 自带的 vi 编辑器（nvi）。
- GNOME 的 libxslt 解析器，用于把 XML/DocBook 转换为 HTML。
- NetBSD 软件包集合中的 TeX 系统。TeX 用作生成 PS 与 PDF 格式的后端。
- 用于绘制图形的 tgif 程序。
- 用于转换图像格式并对图形做小修改的 gimp 与 xv 程序。

非常感谢参与开发这些优秀工具的所有人。
