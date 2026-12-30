package com.sun.net.httpserver;
public class HttpContext { final String p; HttpHandler h; HttpContext(String p, HttpHandler h) { this.p = p; this.h = h; } public String getPath() { return p; } public HttpHandler getHandler() { return h; } public void setHandler(HttpHandler x) { h = x; } }
