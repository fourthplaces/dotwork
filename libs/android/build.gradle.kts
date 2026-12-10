plugins {
    id("com.android.library") version "8.7.2"
    id("org.jetbrains.kotlin.android") version "2.0.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.0.21"
}

val requestedAbis = (findProperty("dotworkAbis") as? String)
    ?.split(",")
    ?.map { it.trim() }
    ?.filter { it.isNotEmpty() }
    ?.takeIf { it.isNotEmpty() }
    ?: listOf("arm64-v8a", "armeabi-v7a", "x86_64")

android {
    namespace = "com.dotwork.player"
    compileSdk = 35

    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")

        externalNativeBuild {
            cmake {
                arguments(
                    "-DDOTWORK_RUST_FFI_INCLUDE=${file("../rust/dotwork-player-ffi/include").absolutePath}",
                    "-DDOTWORK_ANDROID_JNI_LIBS=${file("src/main/jniLibs").absolutePath}"
                )
            }
        }
        ndk {
            abiFilters += requestedAbis
        }
    }

    buildFeatures {
        compose = true
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2024.10.01"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.runtime:runtime")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    // Compile-time verification for Paperclip-emitted Jetpack Compose Material 3 screens (`pc-compose`).
    testImplementation(platform("androidx.compose:compose-bom:2024.10.01"))
    testImplementation("androidx.compose.material3:material3")
    testImplementation("androidx.compose.material:material-icons-core")
    testImplementation("androidx.compose.material:material-icons-extended")
    testImplementation("androidx.compose.ui:ui-tooling-preview")
}
