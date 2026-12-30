import picocli.*; import picocli.CommandLine.*;
@Command(name="demo",mixinStandardHelpOptions=true,version="1.0",description="Une demo")
public class TCli implements Runnable { @Option(names={"-n","--num"},description="nombre") int n; @Parameters String[] f; public void run(){ System.out.println(n+" "+String.join(",",f)); } public static void main(String[] a){ System.out.println(new CommandLine(new TCli()).execute("-n","5","a","b")); CommandLine.usage(new TCli(),System.out,Help.Ansi.OFF); } }
