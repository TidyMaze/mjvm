package java.nio.file;
import java.io.IOException; import java.nio.file.attribute.*;
public interface FileVisitor<T> { FileVisitResult preVisitDirectory(T d, BasicFileAttributes a) throws IOException; FileVisitResult visitFile(T f, BasicFileAttributes a) throws IOException; FileVisitResult visitFileFailed(T f, IOException e) throws IOException; FileVisitResult postVisitDirectory(T d, IOException e) throws IOException; }
