import java.util.Properties

plugins {
    id("com.android.application") version "8.7.2"
}

val engine = Properties().apply {
    rootProject.file("mengine.properties").inputStream().use { load(it) }
}

android {
    namespace = "com.mengine.player"
    compileSdk = 35
    buildToolsVersion = "35.0.0"
    ndkVersion = "27.2.12479018"
    ndkPath = engine.getProperty("ndkPath")

    defaultConfig {
        applicationId = engine.getProperty("applicationId")
        minSdk = 26
        targetSdk = 35
        versionCode = engine.getProperty("versionCode").toInt()
        versionName = engine.getProperty("versionName")
        ndk.abiFilters += engine.getProperty("abis").split(",")
    }
    signingConfigs.getByName("debug") {
        enableV1Signing = true
        enableV2Signing = true
    }
    buildTypes {
        getByName("debug") {
            isDebuggable = true
            signingConfig = null
        }
        getByName("release") {
            isDebuggable = false
            isMinifyEnabled = false
            signingConfig = null
        }
    }
    packaging.jniLibs {
        useLegacyPackaging = false
        keepDebugSymbols += "**/*.so"
    }
    androidResources.noCompress += listOf("mcook", "bin", "ogg", "wav", "ttf", "otf", "ttc", "otc")
}
