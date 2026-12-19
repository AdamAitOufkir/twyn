# JNA + UniFFI use reflection over these.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.** { *; }
-dontwarn java.awt.**

# ML Kit (QR scanner) creates its component registrars by reflection from
# manifest metadata; R8 full mode otherwise strips their constructors and the
# scanner crashes on launch.
-keep class * implements com.google.firebase.components.ComponentRegistrar { public <init>(); }
-keep class com.google.mlkit.common.internal.** { *; }
-keep class com.google.mlkit.vision.codescanner.** { *; }
