// Runs the generated Kotlin bindings on the desktop JVM against the Windows
// build of tandem_ffi, to test the Kotlin <-> Rust layer without a phone.
plugins {
    kotlin("jvm") version "2.4.21"
    application
}
repositories { mavenCentral() }
dependencies {
    implementation("net.java.dev.jna:jna:5.19.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2")
}
kotlin { jvmToolchain(21) }
sourceSets { main { kotlin.srcDirs("src/main/kotlin", "../../apps/android/app/src/main/java/uniffi") } }
application { mainClass.set("CheckKt") }
// ./gradlew run -Plib=<folder with tandem_ffi.dll> --args="<pairing code>"
tasks.named<JavaExec>("run") { systemProperty("jna.library.path", project.findProperty("lib") ?: "") }
