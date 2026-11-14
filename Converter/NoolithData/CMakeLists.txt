add_library(NoolithData STATIC
    include/NoolithData/ActionPlanner.h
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
    include/NoolithData/SavedGame.h
    include/NoolithData/Scheduler.h
    include/NoolithData/Sound.h
    include/NoolithData/SoundEnvironment.h
    include/NoolithData/Text.h
    include/NoolithData/Texture.h
    include/NoolithData/TextureConversion.h
    include/NoolithData/TextureEnhance.h
    include/NoolithData/Video.h
    include/NoolithData/VirtualFileSystem.h
    include/NoolithData/Weather.h
    include/NoolithData/Ui/UiControls.h
    include/NoolithData/Ui/UiCore.h
    include/NoolithData/Ui/UiDialog.h
    include/NoolithData/Ui/UiInput.h
    include/NoolithData/Ui/UiKeyBinding.h
    include/NoolithData/Ui/UiMainMenu.h
    include/NoolithData/Ui/UiSequencer.h
    include/NoolithData/Ui/UiWindow.h
    include/NoolithData/Ui/UiXml.h
    include/NoolithData/Ui/UiXmlInit.h
    src/ActionPlanner.cpp
    src/AiGraph.cpp
    src/Animation.cpp
    src/Archive.cpp
    src/Console.cpp
    src/Conversion.cpp
    src/Crc32.cpp
    src/Details.cpp
    src/Game/Actor.cpp
    src/Game/Characters.cpp
    src/Game/AllSpawn.cpp
    src/Game/Anomaly.cpp
    src/Game/Detector.cpp
    src/Game/Grenade.cpp
    src/Game/Upgrades.cpp
    src/Game/Combat.cpp
    src/Game/Dialog.cpp
    src/Game/Items.cpp
    src/Game/LevelWalker.cpp
    src/Game/PlayerHud.cpp
    src/Game/PostProcess.cpp
    src/Game/ServerEntities.cpp
    src/Game/Tasks.cpp
    src/Game/Trade.cpp
    src/Game/Weapon.cpp
    src/Game/World.cpp
    src/GameMaterials.cpp
    src/GameInstall.cpp
    src/Ini.cpp
    src/Level.cpp
    src/LevelSpawn.cpp
    src/LightAnimations.cpp
    src/LzHuf.cpp
    src/Lzo1x.cpp
    src/Mesh.cpp
    src/Ogf.cpp
    src/Particles.cpp
    src/SavedGame.cpp
    src/Scheduler.cpp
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
    src/Video.cpp
    src/VirtualFileSystem.cpp
    src/Weather.cpp
    src/Ui/UiActorMenu.cpp
    src/Ui/UiControls.cpp
    src/Ui/UiCore.cpp
    src/Ui/UiDialog.cpp
    src/Ui/UiDragDrop.cpp
    src/Ui/UiGame.cpp
    src/Ui/UiHelper.cpp
    src/Ui/UiHud.cpp
    src/Ui/UiInput.cpp
    src/Ui/UiKeyBinding.cpp
    src/Ui/UiMainMenu.cpp
    src/Ui/UiMessages.cpp
    src/Ui/UiPda.cpp
    src/Ui/UiSequencer.cpp
    src/Ui/UiTalk.cpp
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

# Videos (.ogm): libtheora's decoder and libogg, with the headers kept in Source/ThirdParty/Theora.
# On Windows the prebuilt static libraries there; elsewhere the system's, when installed.
set(NOOLITH_THEORA_DIR ${CMAKE_CURRENT_SOURCE_DIR}/../../Source/ThirdParty/Theora)
if(WIN32 AND CMAKE_SIZEOF_VOID_P EQUAL 8)
    set(NOOLITH_THEORA_LIBS ${NOOLITH_THEORA_DIR}/lib/Win64/libtheora_static.lib ${NOOLITH_THEORA_DIR}/lib/Win64/libogg_static.lib)
else()
    find_library(NOOLITH_THEORADEC NAMES theoradec libtheoradec.so.1)
    find_library(NOOLITH_OGG NAMES ogg libogg.so.0)
    if(NOOLITH_THEORADEC AND NOOLITH_OGG)
        set(NOOLITH_THEORA_LIBS ${NOOLITH_THEORADEC} ${NOOLITH_OGG})
    endif()
endif()
if(NOOLITH_THEORA_LIBS)
    target_include_directories(NoolithData PRIVATE ${NOOLITH_THEORA_DIR}/include)
    target_compile_definitions(NoolithData PRIVATE NOOLITH_WITH_THEORA=1)
    target_link_libraries(NoolithData PUBLIC ${NOOLITH_THEORA_LIBS})
else()
    message(STATUS "NoolithData: no libtheoradec/libogg found; videos won't play")
endif()
