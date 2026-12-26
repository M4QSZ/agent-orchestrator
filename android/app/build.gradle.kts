plugins {
    id("com.android.application") version "8.13.1"
    id("org.jetbrains.kotlin.android") version "2.2.20"
}
android {
    namespace = "com.cockpit.mobile"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.cockpit.mobile"
        minSdk = 26
        targetSdk = 34
        versionCode = 128
        versionName = "0.2.201"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
kotlin { jvmToolchain(17) }

dependencies {
    implementation("com.google.zxing:core:3.5.3")
}
