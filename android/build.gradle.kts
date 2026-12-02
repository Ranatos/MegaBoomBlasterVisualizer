import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
}

android {
    namespace = "com.megaboomblaster.visualizer"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.megaboomblaster.visualizer"
        minSdk = 23
        targetSdk = 34
        versionCode = 2
        versionName = "0.2-rust"
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        aidl = false
        buildConfig = false
        shaders = false
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    testImplementation(libs.junit)
}

// Native libraries are generated from source, including on a fresh checkout.
val repositoryRoot = rootDir.parentFile
val buildRust by tasks.registering(Exec::class) {
    workingDir(repositoryRoot)
    commandLine("sh", repositoryRoot.resolve("build-native.sh").absolutePath)
    inputs.files(repositoryRoot.resolve("build-native.sh"), repositoryRoot.resolve("tools/android-env.sh"))
    inputs.files(fileTree(repositoryRoot.resolve("native")) {
        include("**/*.rs", "**/Cargo.toml", "**/Cargo.lock")
        exclude("**/target/**")
    })
    outputs.files(
        file("src/main/jniLibs/armeabi-v7a/libboom.so"),
        file("src/main/jniLibs/arm64-v8a/libboom.so")
    )
    // External Rust/NDK toolchains and flags can change without source changes.
    outputs.upToDateWhen { false }
}
tasks.named("preBuild") { dependsOn(buildRust) }
