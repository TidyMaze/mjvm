package com.sun.net.httpserver;
@FunctionalInterface public interface HttpHandler { void handle(HttpExchange e) throws java.io.IOException; }
