add_library(NoolithData STATIC
    include/NoolithData/Animation.h
    include/NoolithData/Archive.h
    include/NoolithData/Chunks.h
    include/NoolithData/Compression.h
    include/NoolithData/Console.h
    include/NoolithData/Conversion.h
    include/NoolithData/Details.h
    include/NoolithData/FileIo.h
    include/NoolithData/GameMaterials.h
    include/NoolithData/GameInstall.h
    include/NoolithData/Ini.h
    include/NoolithData/Json.h
    include/NoolithData/Level.h
    include/NoolithData/LevelSpawn.h
    include/NoolithData/Mesh.h
    include/NoolithData/Ogf.h
    include/NoolithData/Parallel.h
    include/NoolithData/Particles.h
    include/NoolithData/ParticlesGpu.h
    include/NoolithData/Sound.h
    include/NoolithData/SoundEnvironment.h
    include/NoolithData/Text.h
    include/NoolithData/Texture.h
    include/NoolithData/TextureConversion.h
    include/NoolithData/TextureEnhance.h
    include/NoolithData/VirtualFileSystem.h
    include/NoolithData/Weather.h
    include/NoolithData/Ui/UiControls.h
    include/NoolithData/Ui/UiCore.h
    include/NoolithData/Ui/UiDialog.h
    include/NoolithData/Ui/UiInput.h
    include/NoolithData/Ui/UiKeyBinding.h
    include/NoolithData/Ui/UiMainMenu.h
    include/NoolithData/Ui/UiWindow.h
    include/NoolithData/Ui/UiXml.h
    include/NoolithData/Ui/UiXmlInit.h
    src/Animation.cpp
    src/Archive.cpp
    src/Console.cpp
    src/Conversion.cpp
    src/Crc32.cpp
    src/Details.cpp
    src/GameMaterials.cpp
    src/GameInstall.cpp
    src/Ini.cpp
    src/Level.cpp
    src/LevelSpawn.cpp
    src/LzHuf.cpp
    src/Lzo1x.cpp
    src/Mesh.cpp
    src/Ogf.cpp
    src/Particles.cpp
    src/ParticlesGpu.cpp
    src/Sound.cpp
    src/SoundEnvironment.cpp
    src/Text.cpp
    src/Texture.cpp
    src/TextureConversion.cpp
    src/TextureEnhance.cpp
    third_party/bc7enc_rdo/bc7decomp.cpp
    third_party/bc7enc_rdo/bc7enc.cpp
    third_party/bc7enc_rdo/rgbcx.cpp
    src/TrivialEncryptor.cpp
    src/VirtualFileSystem.cpp
    src/Weather.cpp
    src/Ui/UiControls.cpp
    src/Ui/UiCore.cpp
    src/Ui/UiDialog.cpp
    src/Ui/UiDragDrop.cpp
    src/Ui/UiHelper.cpp
    src/Ui/UiInput.cpp
    src/Ui/UiKeyBinding.cpp
    src/Ui/UiMainMenu.cpp
    src/Ui/UiWindow.cpp
    src/Ui/UiXml.cpp
    src/Ui/UiXmlInit.cpp
)

target_include_directories(NoolithData PUBLIC include)

find_package(Threads REQUIRED)
target_link_libraries(NoolithData PUBLIC Threads::Threads)

if(WIN32)
    target_link_libraries(NoolithData PRIVATE advapi32)
endif()
