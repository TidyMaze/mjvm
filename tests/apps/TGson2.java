import com.google.gson.*; import java.util.*;
public class TGson2 { static class P{String name;int age;List<String> tags=new ArrayList<>();P(){}P(String n,int g){name=n;age=g;tags.add("t");}} public static void main(String[] a){ Gson g=new Gson(); String s=g.toJson(new P("Ann",3)); System.out.println(s); P p=g.fromJson(s,P.class); System.out.println(p.name+p.age+p.tags); } }
