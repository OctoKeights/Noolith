#include "NoolithGpu.h"

#include "DataDrivenShaderPlatformInfo.h"
#include "GlobalShader.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "Misc/App.h"
#include "RHIGPUReadback.h"
#include "RenderGraphBuilder.h"
#include "RenderGraphUtils.h"
#include "RenderingThread.h"
#include "ShaderParameterStruct.h"

static TAutoConsoleVariable<int32> CVarNoolithGpuGrass(
	TEXT("noolith.GpuGrass"), 1, TEXT("Place grass and detail objects on the graphics card (0 = on the CPU)."));

namespace NoolithGpuGrass
{
	class FPlaceCS : public FGlobalShader
	{
	public:
		DECLARE_GLOBAL_SHADER(FPlaceCS);
		SHADER_USE_PARAMETER_STRUCT(FPlaceCS, FGlobalShader);
		BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint4>, Slots)
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float2>, Scales)
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, Triangles)
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<int>, Dither)
			SHADER_PARAMETER(uint32, NumSlots)
			SHADER_PARAMETER(uint32, DSize)
			SHADER_PARAMETER(float, Jitter)
			SHADER_PARAMETER(float, HeightScale)
			SHADER_PARAMETER(uint32, Capacity)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<float4>, Instances)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Counts)
		END_SHADER_PARAMETER_STRUCT()
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters)
		{
			return IsFeatureLevelSupported(Parameters.Platform, ERHIFeatureLevel::SM5);
		}
	};
	IMPLEMENT_GLOBAL_SHADER(FPlaceCS, "/Noolith/NoolithGrass.usf", "PlaceCS", SF_Compute);

	template <typename T>
	FRDGBufferRef Upload(FRDGBuilder& GraphBuilder, const TArray<T>& Data, const TCHAR* Name)
	{
		// Empty arrays still need a valid buffer.
		static const T Zero{};
		const uint32 Count = FMath::Max(1, Data.Num());
		FRDGBufferRef Buffer = GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(sizeof(T), Count), Name);
		GraphBuilder.QueueBufferUpload(Buffer, Data.Num() ? static_cast<const void*>(Data.GetData()) : &Zero, sizeof(T) * Count,
			ERDGInitialDataFlags::NoCopy);
		return Buffer;
	}
}

FNoolithGrassRequest::~FNoolithGrassRequest()
{
	// Dropped before the results came in (the level was left): free the readbacks on the render thread.
	if ((CountsReadback || InstancesReadback) && !IsInRenderingThread())
	{
		FRHIGPUBufferReadback* Counts = CountsReadback.Release();
		FRHIGPUBufferReadback* Data = InstancesReadback.Release();
		ENQUEUE_RENDER_COMMAND(NoolithGrassReadbackFree)([Counts, Data](FRHICommandListImmediate&)
		{
			delete Counts;
			delete Data;
		});
	}
}

bool NoolithGpuGrassAvailable()
{
	return CVarNoolithGpuGrass.GetValueOnGameThread() != 0 && GDynamicRHI != nullptr && FApp::CanEverRender() &&
		GMaxRHIFeatureLevel >= ERHIFeatureLevel::SM5;
}

TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe> NoolithGpuPlaceGrass(FNoolithGrassJob&& Job)
{
	if (!NoolithGpuGrassAvailable() || Job.Slots.Num() == 0 || Job.Dither.Num() != 256)
	{
		return nullptr;
	}
	TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe> Request = MakeShared<FNoolithGrassRequest, ESPMode::ThreadSafe>();
	Request->Job = MoveTemp(Job);
	Request->Capacity = (Request->Job.DSize + 1) * (Request->Job.DSize + 1);
	Request->StartTime = FPlatformTime::Seconds();

	ENQUEUE_RENDER_COMMAND(NoolithGpuPlaceGrass)([Request](FRHICommandListImmediate& RHICmdList)
	{
		using namespace NoolithGpuGrass;
		FGlobalShaderMap* ShaderMap = GetGlobalShaderMap(GMaxRHIFeatureLevel);
		const FNoolithGrassJob& J = Request->Job;
		const uint32 NumSlots = static_cast<uint32>(J.Slots.Num() / 6);

		FRDGBuilder GraphBuilder(RHICmdList);
		FPlaceCS::FParameters* P = GraphBuilder.AllocParameters<FPlaceCS::FParameters>();
		P->Slots = GraphBuilder.CreateSRV(Upload(GraphBuilder, J.Slots, TEXT("Noolith.GrassSlots")));
		P->Scales = GraphBuilder.CreateSRV(Upload(GraphBuilder, J.Scales, TEXT("Noolith.GrassScales")));
		P->Triangles = GraphBuilder.CreateSRV(Upload(GraphBuilder, J.Triangles, TEXT("Noolith.GrassTriangles")));
		P->Dither = GraphBuilder.CreateSRV(Upload(GraphBuilder, J.Dither, TEXT("Noolith.GrassDither")));
		P->NumSlots = NumSlots;
		P->DSize = J.DSize;
		P->Jitter = J.Jitter;
		P->HeightScale = J.HeightScale;
		P->Capacity = Request->Capacity;
		FRDGBufferRef Instances = GraphBuilder.CreateBuffer(
			FRDGBufferDesc::CreateStructuredDesc(sizeof(FVector4f), NumSlots * Request->Capacity * 2), TEXT("Noolith.GrassInstances"));
		FRDGBufferRef Counts = GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(sizeof(uint32), NumSlots), TEXT("Noolith.GrassCounts"));
		P->Instances = GraphBuilder.CreateUAV(Instances);
		P->Counts = GraphBuilder.CreateUAV(Counts);
		FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith Grass"), TShaderMapRef<FPlaceCS>(ShaderMap), P,
			FComputeShaderUtils::GetGroupCount(static_cast<int32>(NumSlots), 64));

		Request->CountsReadback = MakeUnique<FRHIGPUBufferReadback>(TEXT("Noolith.GrassCountsReadback"));
		Request->InstancesReadback = MakeUnique<FRHIGPUBufferReadback>(TEXT("Noolith.GrassInstancesReadback"));
		AddEnqueueCopyPass(GraphBuilder, Request->CountsReadback.Get(), Counts, NumSlots * sizeof(uint32));
		AddEnqueueCopyPass(GraphBuilder, Request->InstancesReadback.Get(), Instances, NumSlots * Request->Capacity * 2 * sizeof(FVector4f));
		GraphBuilder.Execute();
		Request->bReadbackQueued = true;
	});
	return Request;
}

void NoolithGpuPollGrass(const TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe>& Request)
{
	if (!Request || Request->IsDone())
	{
		return;
	}
	// Results are read back on the render thread once the graphics card has them (no waiting).
	ENQUEUE_RENDER_COMMAND(NoolithGpuPollGrass)([Request](FRHICommandListImmediate&)
	{
		if (Request->IsDone() || !Request->bReadbackQueued)
		{
			return;
		}
		const bool bTimedOut = FPlatformTime::Seconds() - Request->StartTime > 10.0;
		if (!Request->CountsReadback->IsReady() || !Request->InstancesReadback->IsReady())
		{
			if (bTimedOut)
			{
				Request->bOk = false;
				Request->bDone = true;
			}
			return;
		}
		const uint32 NumSlots = static_cast<uint32>(Request->Job.Slots.Num() / 6);
		const uint32* Counts = static_cast<const uint32*>(Request->CountsReadback->Lock(NumSlots * sizeof(uint32)));
		const FVector4f* Data = static_cast<const FVector4f*>(Request->InstancesReadback->Lock(NumSlots * Request->Capacity * 2 * sizeof(FVector4f)));
		Request->Instances.SetNum(NumSlots);
		if (Counts && Data)
		{
			for (uint32 S = 0; S < NumSlots; ++S)
			{
				const uint32 Count = FMath::Min(Counts[S], Request->Capacity);
				TArray<FNoolithGrassInstance>& Out = Request->Instances[S];
				Out.Reserve(Count);
				for (uint32 I = 0; I < Count; ++I)
				{
					const FVector4f& A = Data[(S * Request->Capacity + I) * 2];
					const FVector4f& B = Data[(S * Request->Capacity + I) * 2 + 1];
					Out.Add({FVector3f(A.X, A.Y, A.Z), A.W, B.X, static_cast<uint32>(B.Y + 0.5f)});
				}
			}
			Request->bOk = true;
		}
		Request->CountsReadback->Unlock();
		Request->InstancesReadback->Unlock();
		Request->CountsReadback.Reset();
		Request->InstancesReadback.Reset();
		Request->Job = FNoolithGrassJob(); // free the uploads
		Request->bDone = true;
	});
}
