#include "NoolithGpu.h"

#include "NoolithData/Particles.h"
#include "NoolithData/ParticlesGpu.h"

#include "DataDrivenShaderPlatformInfo.h"
#include "GlobalShader.h"
#include "HAL/IConsoleManager.h"
#include "Misc/App.h"
#include "Misc/ScopeLock.h"
#include "RHIGPUReadback.h"
#include "RenderGraphBuilder.h"
#include "RenderGraphUtils.h"
#include "RenderingThread.h"
#include "ShaderParameterStruct.h"
#include "TextureResource.h"

#include <array>
#include <vector>

static TAutoConsoleVariable<int32> CVarNoolithGpuParticles(
	TEXT("noolith.GpuParticles"), 1,
	TEXT("Simulate the games' particle effects on the graphics card (0 = on the CPU). Takes effect for effects started afterwards."));

namespace NoolithGpuParticles
{
	namespace G = noolith::gpu;

	BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint>, Defs)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint4>, Actions)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<int>, NoisePerm)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, NoiseGrad)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Emitters)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, ActionStates)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint4>, Particles)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Players)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Items)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Pools)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint>, Regions)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint2>, Cells)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint>, CellTris)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, Tris)
		SHADER_PARAMETER_RDG_TEXTURE_UAV(RWTexture2D<float4>, RenderData)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint>, List)
		SHADER_PARAMETER(uint32, ListCount)
		SHADER_PARAMETER(uint32, ForceRender)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint4>, Commands)
		SHADER_PARAMETER(uint32, CommandCount)
		SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint4>, Writes)
		SHADER_PARAMETER(uint32, WriteCount)
		SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Status)
	END_SHADER_PARAMETER_STRUCT()

	// Shader Model 6 only: the kernels rely on DXC (barriers in loops whose bounds live in group
	// shared memory). On older cards the CPU simulation (NoolithData/Particles.h) is used.
	static bool ShouldCompile(const FGlobalShaderPermutationParameters& Parameters)
	{
		return IsFeatureLevelSupported(Parameters.Platform, ERHIFeatureLevel::SM6);
	}

#define NOOLITH_PARTICLE_SHADER(Class, Entry)                                                                  \
	class Class : public FGlobalShader                                                                         \
	{                                                                                                          \
	public:                                                                                                    \
		DECLARE_GLOBAL_SHADER(Class);                                                                          \
		using FParameters = NoolithGpuParticles::FParameters;                                                  \
		SHADER_USE_PARAMETER_STRUCT(Class, FGlobalShader);                                                     \
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& P) { return ShouldCompile(P); } \
	};                                                                                                         \
	IMPLEMENT_GLOBAL_SHADER(Class, "/Noolith/NoolithParticles.usf", Entry, SF_Compute);

	NOOLITH_PARTICLE_SHADER(FWriteCS, "WriteCS")
	NOOLITH_PARTICLE_SHADER(FPlayerCS, "PlayerCS")
	NOOLITH_PARTICLE_SHADER(FEffectCS, "EffectCS")
	NOOLITH_PARTICLE_SHADER(FPlayerFinishCS, "PlayerFinishCS")
#undef NOOLITH_PARTICLE_SHADER

	using FUint4 = std::array<uint32, 4>;

	/** A buffer kept from frame to frame, grown (keeping its contents) when more is needed. */
	static FRDGBufferRef Persistent(FRDGBuilder& GraphBuilder, TRefCountPtr<FRDGPooledBuffer>& Pooled, uint32 Stride, uint32 Count,
		const TCHAR* Name)
	{
		Count = FMath::Max(Count, 1u);
		if (Pooled && Pooled->Desc.NumElements >= Count)
		{
			return GraphBuilder.RegisterExternalBuffer(Pooled);
		}
		const uint32 NewCount = FMath::Max(Count, Pooled ? Pooled->Desc.NumElements * 2u : 1024u);
		FRDGBufferRef Buffer = GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(Stride, NewCount), Name);
		AddClearUAVPass(GraphBuilder, GraphBuilder.CreateUAV(Buffer), 0u);
		if (Pooled)
		{
			FRDGBufferRef Old = GraphBuilder.RegisterExternalBuffer(Pooled);
			AddCopyBufferPass(GraphBuilder, Buffer, 0, Old, 0, Pooled->Desc.GetSize());
		}
		Pooled = GraphBuilder.ConvertToExternalBuffer(Buffer);
		return Buffer;
	}

	template <typename T>
	static FRDGBufferRef Upload(FRDGBuilder& GraphBuilder, const TCHAR* Name, const TArray<T>& Data)
	{
		static const T Zero{};
		const uint32 Count = static_cast<uint32>(FMath::Max(1, Data.Num()));
		return CreateStructuredBuffer(GraphBuilder, Name, sizeof(T), Count, Data.Num() ? static_cast<const void*>(Data.GetData()) : &Zero,
			uint64(sizeof(T)) * Count);
	}

	template <typename T>
	static FRDGBufferRef UploadStatic(FRDGBuilder& GraphBuilder, TRefCountPtr<FRDGPooledBuffer>& Pooled, const TCHAR* Name,
		const TArray<T>* Data)
	{
		if (Data || !Pooled)
		{
			static const TArray<T> Empty;
			FRDGBufferRef Buffer = Upload(GraphBuilder, Name, Data ? *Data : Empty);
			Pooled = GraphBuilder.ConvertToExternalBuffer(Buffer);
			return Buffer;
		}
		return GraphBuilder.RegisterExternalBuffer(Pooled);
	}

	/** What one frame sends to the render thread. */
	struct FFrame
	{
		TArray<FUint4> Writes;
		TArray<FUint4> Commands;
		TArray<uint32> Effects, Children, Players;
		uint32 Emitters = 0, ActionStates = 0, Slots = 0, PlayerCount = 0, Items = 0, Pools = 0;
		bool bForceRender = false;
		uint64 Frame = 0;
		// set when they change
		TSharedPtr<TArray<uint32>> Defs;
		TSharedPtr<TArray<FUint4>> Actions;
		TSharedPtr<TArray<int32>> NoisePerm;
		TSharedPtr<TArray<FVector4f>> NoiseGrad;
		TSharedPtr<TArray<uint32>> Regions;
		TSharedPtr<TArray<FUintVector2>> Cells;
		TSharedPtr<TArray<uint32>> CellTris;
		TSharedPtr<TArray<FVector4f>> Tris;
	};

	/** The render thread's side. */
	struct FState
	{
		TRefCountPtr<FRDGPooledBuffer> Defs, Actions, NoisePerm, NoiseGrad, Regions, Cells, CellTris, Tris;
		TRefCountPtr<FRDGPooledBuffer> Emitters, ActionStates, Particles, Players, Items, Pools, StatusBuffer;
		bool bHasTables = false;

		struct FReadback
		{
			TUniquePtr<FRHIGPUBufferReadback> Buffer;
			uint64 Frame = 0;
			uint32 Count = 0;
			bool bPending = false;
		};
		FReadback Readbacks[4];
		uint32 NextReadback = 0;

		// The last status the graphics card reported (game thread reads it under the lock).
		FCriticalSection Lock;
		TArray<uint8> Status;
		uint64 StatusFrame = 0;

		void Run(FRHICommandListImmediate& RHICmdList, FFrame& F, FTextureRenderTargetResource* Target);
		void Poll();
	};

	void FState::Poll()
	{
		for (FReadback& R : Readbacks)
		{
			if (!R.bPending || !R.Buffer->IsReady())
			{
				continue;
			}
			const uint32* Data = static_cast<const uint32*>(R.Buffer->Lock(R.Count * static_cast<uint32>(sizeof(uint32))));
			{
				FScopeLock ScopeLock(&Lock);
				if (R.Frame > StatusFrame)
				{
					Status.SetNumZeroed(R.Count);
					for (uint32 i = 0; i < R.Count; ++i)
					{
						Status[i] = Data[i] != 0u ? 1 : 0;
					}
					StatusFrame = R.Frame;
				}
			}
			R.Buffer->Unlock();
			R.bPending = false;
		}
	}

	void FState::Run(FRHICommandListImmediate& RHICmdList, FFrame& F, FTextureRenderTargetResource* Target)
	{
		Poll();
		if (!F.Defs && !bHasTables)
		{
			return; // no library yet
		}
		bHasTables = true;
		FGlobalShaderMap* ShaderMap = GetGlobalShaderMap(GMaxRHIFeatureLevel);
		FRDGBuilder GraphBuilder(RHICmdList);

		FParameters Base;
		FMemory::Memzero(Base);
		Base.Defs = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, Defs, TEXT("Noolith.ParticleDefs"), F.Defs.Get()));
		Base.Actions = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, Actions, TEXT("Noolith.ParticleActions"), F.Actions.Get()));
		Base.NoisePerm = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, NoisePerm, TEXT("Noolith.ParticleNoisePerm"), F.NoisePerm.Get()));
		Base.NoiseGrad = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, NoiseGrad, TEXT("Noolith.ParticleNoiseGrad"), F.NoiseGrad.Get()));
		Base.Regions = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, Regions, TEXT("Noolith.ParticleRegions"), F.Regions.Get()));
		Base.Cells = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, Cells, TEXT("Noolith.ParticleCells"), F.Cells.Get()));
		Base.CellTris = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, CellTris, TEXT("Noolith.ParticleCellTris"), F.CellTris.Get()));
		Base.Tris = GraphBuilder.CreateSRV(UploadStatic(GraphBuilder, Tris, TEXT("Noolith.ParticleTris"), F.Tris.Get()));

		Base.Emitters = GraphBuilder.CreateUAV(Persistent(GraphBuilder, Emitters, 4, F.Emitters * G::EmitterDwords, TEXT("Noolith.ParticleEmitters")));
		Base.ActionStates = GraphBuilder.CreateUAV(Persistent(GraphBuilder, ActionStates, 4, F.ActionStates, TEXT("Noolith.ParticleActionStates")));
		Base.Particles = GraphBuilder.CreateUAV(Persistent(GraphBuilder, Particles, 16, F.Slots * G::ParticleVecs, TEXT("Noolith.Particles")));
		Base.Players = GraphBuilder.CreateUAV(Persistent(GraphBuilder, Players, 4, F.PlayerCount * G::PlayerDwords, TEXT("Noolith.ParticlePlayers")));
		Base.Items = GraphBuilder.CreateUAV(Persistent(GraphBuilder, Items, 4, F.Items * G::ItemDwords, TEXT("Noolith.ParticleItems")));
		Base.Pools = GraphBuilder.CreateUAV(Persistent(GraphBuilder, Pools, 4, F.Pools * G::PoolDwords, TEXT("Noolith.ParticlePools")));
		FRDGBufferRef StatusRDG = Persistent(GraphBuilder, StatusBuffer, 4, F.PlayerCount, TEXT("Noolith.ParticleStatus"));
		Base.Status = GraphBuilder.CreateUAV(StatusRDG);

		FRDGTextureRef RenderData = nullptr;
		if (Target && Target->GetRenderTargetTexture())
		{
			RenderData = GraphBuilder.RegisterExternalTexture(CreateRenderTarget(Target->GetRenderTargetTexture(), TEXT("Noolith.ParticleRenderData")));
			Base.RenderData = GraphBuilder.CreateUAV(RenderData);
		}
		else
		{
			FRDGTextureRef Dummy = GraphBuilder.CreateTexture(FRDGTextureDesc::Create2D(FIntPoint(1, 1), PF_A32B32G32R32F,
				FClearValueBinding::None, TexCreate_ShaderResource | TexCreate_UAV), TEXT("Noolith.ParticleRenderDummy"));
			Base.RenderData = GraphBuilder.CreateUAV(Dummy);
		}
		Base.ForceRender = F.bForceRender ? 1u : 0u;
		static const TArray<uint32> NoList;
		Base.List = GraphBuilder.CreateSRV(Upload(GraphBuilder, TEXT("Noolith.ParticleNoList"), NoList));
		Base.Commands = GraphBuilder.CreateSRV(Upload(GraphBuilder, TEXT("Noolith.ParticleCommands"), F.Commands));
		Base.CommandCount = static_cast<uint32>(F.Commands.Num()) / 6u;
		Base.Writes = GraphBuilder.CreateSRV(Upload(GraphBuilder, TEXT("Noolith.ParticleWrites"), F.Writes));
		Base.WriteCount = static_cast<uint32>(F.Writes.Num());

		auto Pass = [&](auto Shader, const TCHAR* Name, const TArray<uint32>* List, FIntVector Groups) {
			FParameters* P = GraphBuilder.AllocParameters<FParameters>();
			*P = Base;
			if (List)
			{
				P->List = GraphBuilder.CreateSRV(Upload(GraphBuilder, TEXT("Noolith.ParticleList"), *List));
				P->ListCount = static_cast<uint32>(List->Num());
			}
			FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith %s", Name), Shader, P, Groups);
		};
		auto Linear = [](uint32 Count) { return FIntVector(FMath::DivideAndRoundUp(FMath::Max(Count, 1u), 64u), 1, 1); };
		auto Wide = [](uint32 Count) {
			Count = FMath::Max(Count, 1u);
			return FIntVector(static_cast<int32>(FMath::Min(Count, 65535u)), static_cast<int32>(FMath::DivideAndRoundUp(Count, 65535u)), 1);
		};

		if (F.Writes.Num() > 0)
		{
			Pass(TShaderMapRef<FWriteCS>(ShaderMap), TEXT("ParticleWrites"), nullptr, Linear(Base.WriteCount));
		}
		if (Base.CommandCount > 0)
		{
			Pass(TShaderMapRef<FPlayerCS>(ShaderMap), TEXT("ParticlePlayers"), nullptr, Linear(Base.CommandCount));
		}
		if (F.Effects.Num() > 0)
		{
			Pass(TShaderMapRef<FEffectCS>(ShaderMap), TEXT("ParticleEffects"), &F.Effects, Wide(F.Effects.Num()));
		}
		if (F.Children.Num() > 0)
		{
			Pass(TShaderMapRef<FEffectCS>(ShaderMap), TEXT("ParticleChildEffects"), &F.Children, Wide(F.Children.Num()));
		}
		if (F.Players.Num() > 0)
		{
			Pass(TShaderMapRef<FPlayerFinishCS>(ShaderMap), TEXT("ParticlePlayersFinish"), &F.Players, Linear(F.Players.Num()));
		}
		if (RenderData)
		{
			GraphBuilder.SetTextureAccessFinal(RenderData, ERHIAccess::SRVMask);
		}

		// Which players still play, read back a frame or two later.
		FReadback& R = Readbacks[NextReadback];
		if (!R.bPending && F.PlayerCount > 0)
		{
			if (!R.Buffer)
			{
				R.Buffer = MakeUnique<FRHIGPUBufferReadback>(TEXT("Noolith.ParticleStatusReadback"));
			}
			AddEnqueueCopyPass(GraphBuilder, R.Buffer.Get(), StatusRDG, F.PlayerCount * static_cast<uint32>(sizeof(uint32)));
			R.Frame = F.Frame;
			R.Count = F.PlayerCount;
			R.bPending = true;
			NextReadback = (NextReadback + 1) % UE_ARRAY_COUNT(Readbacks);
		}
		GraphBuilder.Execute();
	}
}

bool NoolithGpuParticlesAvailable()
{
	if (CVarNoolithGpuParticles.GetValueOnGameThread() == 0 || GDynamicRHI == nullptr || !FApp::CanEverRender() ||
		GMaxRHIFeatureLevel < ERHIFeatureLevel::SM6)
	{
		return false;
	}
	FGlobalShaderMap* ShaderMap = GetGlobalShaderMap(GMaxRHIFeatureLevel);
	return ShaderMap && TShaderMapRef<NoolithGpuParticles::FEffectCS>(ShaderMap).IsValid() &&
		TShaderMapRef<NoolithGpuParticles::FPlayerCS>(ShaderMap).IsValid();
}

struct FNoolithGpuParticles::FImpl
{
	std::shared_ptr<const noolith::ParticleLibrary> Library;
	bool bLibraryDirty = false;
	noolith::gpu::ParticleAllocators Alloc;
	TArray<NoolithGpuParticles::FUint4> Writes;
	struct FCommand
	{
		uint32 Ops = 0, MS = 0;
		float M[16] = {};
		FVector3f Velocity = FVector3f::ZeroVector;
	};
	TMap<uint32, FCommand> Commands;
	TArray<uint32> CommandOrder;
	TMap<uint32, noolith::gpu::ParticlePlayerLayout> Live;
	TMap<uint32, noolith::gpu::ParticleCollisionRegion> Regions;
	bool bRegionsDirty = false;
	TMap<uint32, uint64> Created; // frame each live player was made
	TSet<uint32> Fresh;           // made since the last Flush: run once so its sprites start hidden
	uint64 Frame = 1;
	TSharedRef<NoolithGpuParticles::FState, ESPMode::ThreadSafe> State = MakeShared<NoolithGpuParticles::FState, ESPMode::ThreadSafe>();

	void AddWrites(const std::vector<noolith::gpu::ParticleWrite>& In)
	{
		for (const noolith::gpu::ParticleWrite& W : In)
		{
			Writes.Add({W.buffer, W.dword, W.value, 0u});
		}
	}
};

FNoolithGpuParticles::FNoolithGpuParticles() : Impl(MakeUnique<FImpl>()) {}

FNoolithGpuParticles::~FNoolithGpuParticles()
{
	// The render thread may still have work that refers to the state; it holds its own reference.
	ENQUEUE_RENDER_COMMAND(NoolithParticlesRelease)([State = Impl->State](FRHICommandListImmediate&) {});
}

void FNoolithGpuParticles::SetLibrary(std::shared_ptr<const noolith::ParticleLibrary> Library)
{
	if (Library != Impl->Library)
	{
		Impl->Library = MoveTemp(Library);
		Impl->bLibraryDirty = true;
	}
}

bool FNoolithGpuParticles::CreatePlayer(const FString& Name, uint32 Seed, noolith::gpu::ParticlePlayerLayout& Out)
{
	if (!Impl->Library)
	{
		return false;
	}
	std::vector<noolith::gpu::ParticleWrite> W;
	if (!noolith::gpu::BuildParticlePlayer(*Impl->Library, TCHAR_TO_UTF8(*Name), Seed, Impl->Alloc, Out, W))
	{
		return false;
	}
	Impl->AddWrites(W);
	Impl->Live.Add(Out.player, Out);
	Impl->Created.Add(Out.player, Impl->Frame);
	Impl->Fresh.Add(Out.player);
	return true;
}

void FNoolithGpuParticles::DestroyPlayer(const noolith::gpu::ParticlePlayerLayout& Layout)
{
	if (Layout.player == noolith::gpu::None || !Impl->Live.Contains(Layout.player))
	{
		return;
	}
	// Its ranges go back (a new player that gets them writes all of its records afresh).
	Impl->Commands.Remove(Layout.player);
	Impl->CommandOrder.Remove(Layout.player);
	Impl->Fresh.Remove(Layout.player);
	if (Impl->Regions.Remove(Layout.player) > 0)
	{
		Impl->bRegionsDirty = true;
	}
	Impl->Live.Remove(Layout.player);
	Impl->Created.Remove(Layout.player);
	noolith::gpu::FreeParticlePlayer(Impl->Alloc, Layout);
}

void FNoolithGpuParticles::Command(uint32 Player, uint32 Ops, uint32 MS, const float M[16], const FVector3f& Velocity)
{
	FImpl::FCommand* C = Impl->Commands.Find(Player);
	if (!C)
	{
		C = &Impl->Commands.Add(Player);
		Impl->CommandOrder.Add(Player);
	}
	C->Ops |= Ops;
	if (Ops & noolith::gpu::CMD_ON_FRAME)
	{
		C->MS = MS;
	}
	if (Ops & noolith::gpu::CMD_UPDATE_PARENT)
	{
		FMemory::Memcpy(C->M, M, sizeof(C->M));
		C->Velocity = Velocity;
	}
	if (Ops & noolith::gpu::CMD_STOP)
	{
		C->Ops = (C->Ops & ~noolith::gpu::CMD_STOP_DEFERRED) | (Ops & noolith::gpu::CMD_STOP_DEFERRED);
	}
}

void FNoolithGpuParticles::SetRegion(const noolith::gpu::ParticlePlayerLayout& Layout, const noolith::gpu::ParticleCollisionRegion* Region)
{
	if (Region)
	{
		Impl->Regions.Add(Layout.player, *Region);
	}
	else
	{
		Impl->Regions.Remove(Layout.player);
	}
	Impl->bRegionsDirty = true;
}

bool FNoolithGpuParticles::IsPlaying(uint32 Player) const
{
	const uint64* Created = Impl->Created.Find(Player);
	if (!Created)
	{
		return false;
	}
	NoolithGpuParticles::FState& State = *Impl->State;
	FScopeLock Lock(&State.Lock);
	if (State.StatusFrame <= *Created || !State.Status.IsValidIndex(static_cast<int32>(Player)))
	{
		return true; // not reported since it was made
	}
	return State.Status[Player] != 0;
}

uint32 FNoolithGpuParticles::SlotCount() const
{
	return Impl->Alloc.slots.Size();
}

void FNoolithGpuParticles::Flush(FTextureRenderTargetResource* Target, bool bForceRender)
{
	namespace G = noolith::gpu;
	FImpl& I = *Impl;
	TSharedPtr<NoolithGpuParticles::FFrame, ESPMode::ThreadSafe> F = MakeShared<NoolithGpuParticles::FFrame, ESPMode::ThreadSafe>();
	F->Frame = I.Frame++;
	F->bForceRender = bForceRender;

	if (I.bLibraryDirty && I.Library)
	{
		I.bLibraryDirty = false;
		const G::ParticleTables T = G::BuildParticleTables(*I.Library);
		F->Defs = MakeShared<TArray<uint32>>(TArray<uint32>(T.defs.data(), static_cast<int32>(T.defs.size())));
		F->Actions = MakeShared<TArray<NoolithGpuParticles::FUint4>>(TArray<NoolithGpuParticles::FUint4>(T.actions.data(), static_cast<int32>(T.actions.size())));
		F->NoisePerm = MakeShared<TArray<int32>>(TArray<int32>(T.noisePerm.data(), static_cast<int32>(T.noisePerm.size())));
		F->NoiseGrad = MakeShared<TArray<FVector4f>>();
		for (const auto& Gr : T.noiseGrad)
		{
			F->NoiseGrad->Add(FVector4f(Gr[0], Gr[1], Gr[2], Gr[3]));
		}
	}
	if (I.bRegionsDirty)
	{
		I.bRegionsDirty = false;
		G::ParticleCollisionTables T;
		uint32 Index = 0;
		for (const TPair<uint32, G::ParticleCollisionRegion>& Pair : I.Regions)
		{
			G::AppendCollisionRegion(Pair.Value, T);
			if (const G::ParticlePlayerLayout* L = I.Live.Find(Pair.Key))
			{
				for (uint32 e = 0; e < L->mainEmitters; ++e)
				{
					I.Writes.Add({G::W_EMITTERS, (L->emitterFirst + e) * G::EmitterDwords + G::E_REGION, Index, 0u});
				}
			}
			++Index;
		}
		// players that lost theirs
		for (const TPair<uint32, G::ParticlePlayerLayout>& Pair : I.Live)
		{
			if (!I.Regions.Contains(Pair.Key) && Pair.Value.collides)
			{
				for (uint32 e = 0; e < Pair.Value.mainEmitters; ++e)
				{
					I.Writes.Add({G::W_EMITTERS, (Pair.Value.emitterFirst + e) * G::EmitterDwords + G::E_REGION, G::None, 0u});
				}
			}
		}
		F->Regions = MakeShared<TArray<uint32>>(TArray<uint32>(T.regions.data(), static_cast<int32>(T.regions.size())));
		F->Cells = MakeShared<TArray<FUintVector2>>();
		for (const auto& C : T.cells)
		{
			F->Cells->Add(FUintVector2(C[0], C[1]));
		}
		F->CellTris = MakeShared<TArray<uint32>>(TArray<uint32>(T.cellTris.data(), static_cast<int32>(T.cellTris.size())));
		F->Tris = MakeShared<TArray<FVector4f>>();
		for (const auto& Tr : T.tris)
		{
			F->Tris->Add(FVector4f(Tr[0], Tr[1], Tr[2], Tr[3]));
		}
	}

	std::vector<std::array<uint32, 4>> Packed;
	auto Run = [&](uint32 Player) {
		if (const G::ParticlePlayerLayout* L = I.Live.Find(Player))
		{
			F->Players.Add(Player);
			for (uint32 e = 0; e < L->emitterCount; ++e)
			{
				(e < L->mainEmitters ? F->Effects : F->Children).Add(L->emitterFirst + e);
			}
		}
	};
	for (uint32 Player : I.CommandOrder)
	{
		const FImpl::FCommand& C = I.Commands[Player];
		G::PackParticleCommand(Player, C.Ops, C.MS, C.M, {C.Velocity.X, C.Velocity.Y, C.Velocity.Z}, Packed);
		Run(Player);
		I.Fresh.Remove(Player);
	}
	for (uint32 Player : I.Fresh)
	{
		Run(Player);
	}
	I.Fresh.Reset();
	if (bForceRender)
	{
		F->Effects.Reset();
		F->Children.Reset();
		for (const TPair<uint32, G::ParticlePlayerLayout>& Pair : I.Live)
		{
			for (uint32 e = 0; e < Pair.Value.emitterCount; ++e)
			{
				(e < Pair.Value.mainEmitters ? F->Effects : F->Children).Add(Pair.Value.emitterFirst + e);
			}
		}
	}
	F->Commands.Reserve(static_cast<int32>(Packed.size()));
	for (const auto& P : Packed)
	{
		F->Commands.Add(P);
	}
	// One write per dword (WriteCS runs them in parallel): the last one counts.
	{
		TMap<uint64, int32> Last;
		Last.Reserve(I.Writes.Num());
		for (int32 i = 0; i < I.Writes.Num(); ++i)
		{
			Last.Add((uint64(I.Writes[i][0]) << 32) | I.Writes[i][1], i);
		}
		F->Writes.Reserve(Last.Num());
		for (int32 i = 0; i < I.Writes.Num(); ++i)
		{
			if (Last[(uint64(I.Writes[i][0]) << 32) | I.Writes[i][1]] == i)
			{
				F->Writes.Add(I.Writes[i]);
			}
		}
	}
	I.Writes.Reset();
	I.Commands.Reset();
	I.CommandOrder.Reset();
	F->Emitters = I.Alloc.emitters.Size();
	F->ActionStates = I.Alloc.actionStates.Size();
	F->Slots = I.Alloc.slots.Size();
	F->PlayerCount = I.Alloc.players.Size();
	F->Items = I.Alloc.items.Size();
	F->Pools = I.Alloc.pools.Size();
	if (!F->Defs && F->Writes.Num() == 0 && F->Commands.Num() == 0 && !bForceRender)
	{
		ENQUEUE_RENDER_COMMAND(NoolithParticlesPoll)([State = I.State](FRHICommandListImmediate&) { State->Poll(); });
		return;
	}
	ENQUEUE_RENDER_COMMAND(NoolithParticlesFrame)([State = I.State, F, Target](FRHICommandListImmediate& RHICmdList)
	{
		State->Run(RHICmdList, *F, Target);
	});
}
