// Release builds: CI passes the version from the git tag
// (-Ptwyn.versionName=0.2.0 -Ptwyn.versionCode=200) and signs with a keystore
// from environment variables. Local builds are "-dev" and debug-signed.
val twynVersionName = (findProperty("twyn.versionName") as String?) ?: "0.1.0-dev"
val twynVersionCode = (findProperty("twyn.versionCode") as String?)?.toInt() ?: 1
val twynRepo = (findProperty("twyn.repo") as String?) ?: ""
val keystoreFile: String? = System.getenv("TWYN_KEYSTORE_FILE")

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    // Renaming the app: change applicationId here and app_name in res/values/strings.xml.
    // The Kotlin package (namespace) is internal and can stay.
    namespace = "app.tandem.android"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }

    defaultConfig {
        applicationId = "app.twyn.android"
        minSdk = 33 // Android 13 and newer
        targetSdk = 37
        versionCode = twynVersionCode
        versionName = twynVersionName
        // GitHub "owner/repo" that the update check looks at (gradle.properties).
        buildConfigField("String", "GITHUB_REPO", "\"$twynRepo\"")
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    signingConfigs {
        if (keystoreFile != null) {
            create("release") {
                storeFile = file(keystoreFile)
                storePassword = System.getenv("TWYN_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("TWYN_KEY_ALIAS")
                keyPassword = System.getenv("TWYN_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without a keystore (local builds) the APK is signed with the debug key
            // so it still installs. Official releases are signed in CI.
            signingConfig = signingConfigs.getByName(if (keystoreFile != null) "release" else "debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging { jniLibs { useLegacyPackaging = false } }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(composeBom)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-process:2.11.1")
    implementation("androidx.documentfile:documentfile:1.1.0")
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // UniFFI bindings load the Rust library through JNA.
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}
