package java.lang;
import java.util.*;
/** Programs cannot start others. */
public final class ProcessBuilder { private final List<String> c; public ProcessBuilder(List<String> c) { this.c = c; } public ProcessBuilder(String... c) { this(new ArrayList<>(Arrays.asList(c))); } public List<String> command() { return c; } public ProcessBuilder redirectErrorStream(boolean b) { return this; } public Process start() throws java.io.IOException { throw new java.io.IOException("Cannot run program \"" + c.get(0) + "\": not supported by mjvm"); } }
