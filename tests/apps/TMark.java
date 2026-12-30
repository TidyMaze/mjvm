import org.commonmark.parser.*; import org.commonmark.renderer.html.*;
public class TMark { public static void main(String[] a){ System.out.println(HtmlRenderer.builder().build().render(Parser.builder().build().parse("# Titre\n\nUn *test* **fort** `code` [l](http://x.y)\n\n- a\n- b\n\n1. x\n2. y\n\n> q\n\n```java\nint x;\n```\n"))); } }
