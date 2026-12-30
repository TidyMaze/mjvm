package java.beans;
import java.util.*;
public class FeatureDescriptor { private String n; private final Map<String, Object> m = new HashMap<>(); public String getName() { return n; } public void setName(String s) { n = s; } public String getDisplayName() { return n; } public boolean isHidden() { return false; } public boolean isExpert() { return false; } public Object getValue(String k) { return m.get(k); } public void setValue(String k, Object v) { m.put(k, v); } public Enumeration<String> attributeNames() { return Collections.enumeration(m.keySet()); } }
