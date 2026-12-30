package java.security;
public class ProtectionDomain { private final CodeSource c; public ProtectionDomain(CodeSource c, PermissionCollection p) { this.c = c; } public final CodeSource getCodeSource() { return c; } }
