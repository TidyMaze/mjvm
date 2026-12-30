package java.beans;
import java.lang.annotation.*;
@Documented @Target(ElementType.CONSTRUCTOR) @Retention(RetentionPolicy.RUNTIME) public @interface ConstructorProperties { String[] value(); }
