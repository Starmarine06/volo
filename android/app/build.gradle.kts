plugins {
    id("com.android.application")
}

// Working name Volo. Change this id if the public name changes.
val appId = "io.github.starmarine06.volo"

// GeckoView 162 needs compile SDK 37. Target stays at 36, which is what Play requires for new apps.
configurations.all {
    resolutionStrategy {
        // androidx.core 1.19 needs AGP 9.1. 1.16.0 is the release cached here and works with AGP 9.0.0.
        force("androidx.core:core:1.16.0")
    }
}

android {
    namespace = appId
    compileSdk = 37

    defaultConfig {
        applicationId = appId
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0-spike"
        // GeckoView is shipped for arm64 only in this build, so the APK carries only that ABI.
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

dependencies {
    // Mozilla's release-channel GeckoView for arm64. Version pinned on purpose.
    implementation("org.mozilla.geckoview:geckoview-omni-arm64-v8a:162.0.20261218144139")

    testImplementation("junit:junit:4.13.2")
}
