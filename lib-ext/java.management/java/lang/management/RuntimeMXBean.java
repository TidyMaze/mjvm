package java.lang.management;
public interface RuntimeMXBean { String getName(); long getPid(); String getVmName(); String getVmVendor(); String getVmVersion(); String getSpecVersion(); java.util.List<String> getInputArguments(); long getUptime(); long getStartTime(); }
