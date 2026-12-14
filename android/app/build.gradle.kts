plugins {
    id("com.android.application")
}

android {
    namespace = "sh.foki.blayt"
    compileSdk = 35

    defaultConfig {
        applicationId = "sh.foki.blayt"
        minSdk = 29
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        ndk {
            abiFilters += if (project.hasProperty("emulator")) listOf("arm64-v8a", "x86_64") else listOf("arm64-v8a")
        }
        buildConfigField("String", "UPDATE_REPOSITORY", "\"${providers.gradleProperty("updateRepository").get()}\"")
    }
    ndkVersion = "27.2.12479018"
    buildFeatures {
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging {
        jniLibs {
            useLegacyPackaging = true
            keepDebugSymbols += setOf("**/libblayt_server.so", "**/libblayt_android.so")
        }
    }
    androidResources {
        noCompress += "zip"
    }
}
