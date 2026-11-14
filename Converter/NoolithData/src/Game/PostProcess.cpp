#include "NoolithData/Game/PostProcess.h"

#include <algorithm>
#include <cmath>
#include <cstring>

namespace noolith::game
{
namespace
{
// IReader::r_float_q16.
bool ReadQ16(const std::uint8_t* data, std::size_t size, std::size_t& pos, float lo, float hi, float& out)
{
    if (pos + 2 > size)
        return false;
    std::uint16_t v;
    std::memcpy(&v, data + pos, 2);
    pos += 2;
    out = static_cast<float>(v) * (hi - lo) / 65535.0f + lo;
    return true;
}
template <typename T>
bool ReadRaw(const std::uint8_t* data, std::size_t size, std::size_t& pos, T& out)
{
    if (pos + sizeof(T) > size)
        return false;
    std::memcpy(&out, data + pos, sizeof(T));
    pos += sizeof(T);
    return true;
}

// interp.cpp
float Range(float v, float lo, float hi, int* i)
{
    const float r = hi - lo;
    if (r == 0.0f)
    {
        if (i)
            *i = 0;
        return lo;
    }
    const float v2 = lo + v - r * std::floor(v / r);
    if (i)
        *i = -static_cast<int>((v2 - v) / r + (v2 > v ? 0.5f : -0.5f));
    return v2;
}
void HermiteCoefficients(float t, float& h1, float& h2, float& h3, float& h4)
{
    const float t2 = t * t, t3 = t * t2;
    h2 = 3.0f * t2 - t3 - t3;
    h1 = 1.0f - h2;
    h4 = t3 - t2;
    h3 = h4 - t2 + t;
}
float BezierValue(float x0, float x1, float x2, float x3, float t)
{
    const float t2 = t * t, t3 = t2 * t;
    const float c = 3.0f * (x1 - x0);
    const float b = 3.0f * (x2 - x1) - c;
    const float a = x3 - x0 - c - b;
    return a * t3 + b * t2 + c * t + x0;
}
float Bezier2Time(float x0, float x1, float x2, float x3, float time, float t0, float t1)
{
    // (X-Ray recurses until the curve's time is within 0.0001; a bound keeps a flat curve from running on.)
    float t = t0 + (t1 - t0) * 0.5f;
    for (int i = 0; i < 64; ++i)
    {
        t = t0 + (t1 - t0) * 0.5f;
        const float v = BezierValue(x0, x1, x2, x3, t);
        if (std::fabs(time - v) <= 0.0001f)
            break;
        if (v > time)
            t1 = t;
        else
            t0 = t;
    }
    return t;
}
float Bezier2Value(const Envelope::Key& key0, const Envelope::Key& key1, float time)
{
    const float x = key0.shape == Envelope::Bezier2 ? key0.time + key0.param[2] : key0.time + (key1.time - key0.time) / 3.0f;
    const float t = Bezier2Time(key0.time, x, key1.time + key1.param[0], key1.time, time, 0.0f, 1.0f);
    const float y = key0.shape == Envelope::Bezier2 ? key0.value + key0.param[3] : key0.value + key0.param[1] / 3.0f;
    return BezierValue(key0.value, y, key1.param[1] + key1.value, key1.value, t);
}
float Outgoing(const Envelope::Key* key0p, const Envelope::Key& key0, const Envelope::Key& key1)
{
    float out = 0.0f;
    switch (key0.shape)
    {
    case Envelope::Tcb:
    {
        const float a = (1.0f - key0.tension) * (1.0f + key0.continuity) * (1.0f + key0.bias);
        const float b = (1.0f - key0.tension) * (1.0f - key0.continuity) * (1.0f - key0.bias);
        const float d = key1.value - key0.value;
        if (key0p)
            out = (key1.time - key0.time) / (key1.time - key0p->time) * (a * (key0.value - key0p->value) + b * d);
        else
            out = b * d;
        break;
    }
    case Envelope::Line:
    {
        const float d = key1.value - key0.value;
        if (key0p)
            out = (key1.time - key0.time) / (key1.time - key0p->time) * (key0.value - key0p->value + d);
        else
            out = d;
        break;
    }
    case Envelope::Bezier:
    case Envelope::Hermite:
        out = key0.param[1];
        if (key0p)
            out *= (key1.time - key0.time) / (key1.time - key0p->time);
        break;
    case Envelope::Bezier2:
        out = key0.param[3] * (key1.time - key0.time);
        if (std::fabs(key0.param[2]) > 1e-5f)
            out /= key0.param[2];
        else
            out *= 1e5f;
        break;
    default: break;
    }
    return out;
}
float Incoming(const Envelope::Key& key0, const Envelope::Key& key1, const Envelope::Key* key1n)
{
    float in = 0.0f;
    switch (key1.shape)
    {
    case Envelope::Line:
    {
        const float d = key1.value - key0.value;
        if (key1n)
            in = (key1.time - key0.time) / (key1n->time - key0.time) * (key1n->value - key1.value + d);
        else
            in = d;
        break;
    }
    case Envelope::Tcb:
    {
        const float a = (1.0f - key1.tension) * (1.0f - key1.continuity) * (1.0f + key1.bias);
        const float b = (1.0f - key1.tension) * (1.0f + key1.continuity) * (1.0f - key1.bias);
        const float d = key1.value - key0.value;
        if (key1n)
            in = (key1.time - key0.time) / (key1n->time - key0.time) * (b * (key1n->value - key1.value) + a * d);
        else
            in = a * d;
        break;
    }
    case Envelope::Bezier:
    case Envelope::Hermite:
        in = key1.param[0];
        if (key1n)
            in *= (key1.time - key0.time) / (key1n->time - key0.time);
        break;
    case Envelope::Bezier2:
        in = key1.param[1] * (key1.time - key0.time);
        if (std::fabs(key1.param[0]) > 1e-5f)
            in /= key1.param[0];
        else
            in *= 1e5f;
        break;
    default: break;
    }
    return in;
}
} // namespace

bool Envelope::Load(const std::uint8_t* data, std::size_t size, std::size_t& pos)
{
    keys.clear();
    std::uint8_t pre = 0, post = 0;
    std::uint16_t count = 0;
    if (!ReadRaw(data, size, pos, pre) || !ReadRaw(data, size, pos, post) || !ReadRaw(data, size, pos, count))
        return false;
    behavior[0] = pre;
    behavior[1] = post;
    keys.resize(count);
    for (Key& k : keys)
    {
        // st_Key::Load_2
        if (!ReadRaw(data, size, pos, k.value) || !ReadRaw(data, size, pos, k.time) || !ReadRaw(data, size, pos, k.shape))
            return false;
        if (k.shape != Step)
        {
            if (!ReadQ16(data, size, pos, -32.0f, 32.0f, k.tension) || !ReadQ16(data, size, pos, -32.0f, 32.0f, k.continuity) ||
                !ReadQ16(data, size, pos, -32.0f, 32.0f, k.bias))
                return false;
            for (float& p : k.param)
                if (!ReadQ16(data, size, pos, -32.0f, 32.0f, p))
                    return false;
        }
    }
    return true;
}

float Envelope::Length() const { return keys.empty() ? 0.0f : keys.back().time - keys.front().time; }

float Envelope::Evaluate(float time) const
{
    if (keys.empty())
        return 0.0f;
    if (keys.size() == 1)
        return keys[0].value;
    const std::size_t count = keys.size();
    const Key& first = keys[0];
    const Key& last = keys[count - 1];
    float offset = 0.0f;
    int wraps = 0;
    if (time < first.time)
    {
        switch (behavior[0])
        {
        case Reset: return 0.0f;
        case Constant: return first.value;
        case Repeat: time = Range(time, first.time, last.time, nullptr); break;
        case Oscillate:
            time = Range(time, first.time, last.time, &wraps);
            if (wraps % 2)
                time = last.time - first.time - time;
            break;
        case Offset:
            time = Range(time, first.time, last.time, &wraps);
            offset = static_cast<float>(wraps) * (last.value - first.value);
            break;
        case Linear: return Outgoing(nullptr, first, keys[1]) / (keys[1].time - first.time) * (time - first.time) + first.value;
        default: break;
        }
    }
    else if (time > last.time)
    {
        switch (behavior[1])
        {
        case Reset: return 0.0f;
        case Constant: return last.value;
        case Repeat: time = Range(time, first.time, last.time, nullptr); break;
        case Oscillate:
            time = Range(time, first.time, last.time, &wraps);
            if (wraps % 2)
                time = last.time - first.time - time;
            break;
        case Offset:
            time = Range(time, first.time, last.time, &wraps);
            offset = static_cast<float>(wraps) * (last.value - first.value);
            break;
        case Linear: return Incoming(keys[count - 2], last, nullptr) / (last.time - keys[count - 2].time) * (time - last.time) + last.value;
        default: break;
        }
    }
    std::size_t k = 0;
    while (k + 2 < count && time > keys[k + 1].time)
        ++k;
    const Key& key0 = keys[k];
    const Key& key1 = keys[k + 1];
    const Key* key0p = k > 0 ? &keys[k - 1] : nullptr;
    const Key* key1n = k + 2 < count ? &keys[k + 2] : nullptr;
    if (time == key0.time)
        return key0.value + offset;
    if (time == key1.time || key1.time == key0.time)
        return key1.value + offset;
    const float t = (time - key0.time) / (key1.time - key0.time);
    switch (key1.shape)
    {
    case Tcb:
    case Bezier:
    case Hermite:
    {
        const float out = Outgoing(key0p, key0, key1), in = Incoming(key0, key1, key1n);
        float h1, h2, h3, h4;
        HermiteCoefficients(t, h1, h2, h3, h4);
        return h1 * key0.value + h2 * key1.value + h3 * out + h4 * in + offset;
    }
    case Bezier2: return Bezier2Value(key0, key1, time) + offset;
    case Line: return key0.value + t * (key1.value - key0.value) + offset;
    case Step: return key0.value + offset;
    default: return offset;
    }
}

bool PostProcessInfo::IsIdentity(float epsilon) const
{
    const PostProcessInfo identity;
    auto same = [epsilon](float a, float b) { return std::fabs(a - b) <= epsilon; };
    for (std::size_t i = 0; i < 3; ++i)
        if (!same(colorBase[i], identity.colorBase[i]) || !same(colorGray[i], identity.colorGray[i]) || !same(colorAdd[i], identity.colorAdd[i]))
            return false;
    return same(blur, 0.0f) && same(gray, 0.0f) && same(dualityH, 0.0f) && same(dualityV, 0.0f) && same(noiseIntensity, 0.0f) &&
           (colorMap1.empty() || same(colorMapInfluence, 0.0f));
}

bool PostProcessAnimation::Load(const std::uint8_t* data, std::size_t size)
{
    // BasicPostProcessAnimator::Load: the version, then the base, add and grey colours (a float
    // and three envelopes each), then the seven values; from version 2 the colour map's too.
    std::size_t pos = 0;
    std::uint32_t version = 0;
    if (!data || !ReadRaw(data, size, pos, version) || version == 0 || version > 16)
        return false;
    auto color = [&](std::array<Envelope, 3>& c) {
        float baseValue = 0.0f;
        return ReadRaw(data, size, pos, baseValue) && c[0].Load(data, size, pos) && c[1].Load(data, size, pos) && c[2].Load(data, size, pos);
    };
    if (!color(base) || !color(add) || !color(grayColor))
        return false;
    for (Envelope* e : {&gray, &blur, &dualityH, &dualityV, &noiseIntensity, &noiseGrain, &noiseFps})
        if (!e->Load(data, size, pos))
            return false;
    colorMap.clear();
    colorMapInfluence = Envelope();
    if (version >= 2)
    {
        if (!colorMapInfluence.Load(data, size, pos))
            return false;
        while (pos < size && data[pos] != 0)
            colorMap.push_back(static_cast<char>(data[pos++]));
    }
    length = 0.0f;
    for (const std::array<Envelope, 3>* c : {&base, &add, &grayColor})
        for (const Envelope& e : *c)
            length = std::max(length, e.Length());
    for (const Envelope* e : {&gray, &blur, &dualityH, &dualityV, &noiseIntensity, &noiseGrain, &noiseFps, &colorMapInfluence})
        length = std::max(length, e->Length());
    return true;
}

PostProcessInfo PostProcessAnimation::Evaluate(float time) const
{
    const PostProcessInfo identity;
    PostProcessInfo out;
    for (std::size_t i = 0; i < 3; ++i)
    {
        // CPostprocessAnimator::Process: the colours are stored about the identity.
        out.colorBase[i] = base[i].Evaluate(time) + identity.colorBase[i];
        out.colorGray[i] = grayColor[i].Evaluate(time) + identity.colorGray[i];
        out.colorAdd[i] = add[i].Evaluate(time) + identity.colorAdd[i];
    }
    out.gray = gray.Evaluate(time);
    out.blur = blur.Evaluate(time);
    out.dualityH = dualityH.Evaluate(time);
    out.dualityV = dualityV.Evaluate(time);
    out.noiseIntensity = noiseIntensity.keys.empty() ? identity.noiseIntensity : noiseIntensity.Evaluate(time);
    out.noiseGrain = noiseGrain.keys.empty() ? identity.noiseGrain : noiseGrain.Evaluate(time);
    out.noiseFps = noiseFps.keys.empty() ? identity.noiseFps : noiseFps.Evaluate(time) * 100.0f;
    out.colorMap1 = colorMap;
    out.colorMapInfluence = colorMapInfluence.Evaluate(time);
    return out;
}

PostProcessEffectors::Effector* PostProcessEffectors::Find(int id)
{
    for (Effector& e : effectors)
        if (e.id == id)
            return &e;
    return nullptr;
}
const PostProcessEffectors::Effector* PostProcessEffectors::Find(int id) const
{
    for (const Effector& e : effectors)
        if (e.id == id)
            return &e;
    return nullptr;
}

void PostProcessEffectors::Add(int id, std::shared_ptr<const PostProcessAnimation> animation, bool cyclic)
{
    Remove(id);
    if (!animation)
        return;
    Effector e;
    e.id = id;
    e.cyclic = cyclic;
    e.lifeTime = cyclic ? 100000.0f : animation->Length();
    e.animation = std::move(animation);
    effectors.push_back(std::move(e));
}

void PostProcessEffectors::Remove(int id)
{
    effectors.erase(std::remove_if(effectors.begin(), effectors.end(), [id](const Effector& e) { return e.id == id; }), effectors.end());
}

bool PostProcessEffectors::Stop(int id, float speed)
{
    Effector* e = Find(id);
    if (!e)
        return false;
    if (!e->stopping)
    {
        e->stopping = true;
        e->factorSpeed = speed;
    }
    return true;
}

bool PostProcessEffectors::SetDesiredFactor(int id, float factor, float speed)
{
    Effector* e = Find(id);
    if (!e)
        return false;
    e->destFactor = factor;
    e->factorSpeed = speed;
    return true;
}

bool PostProcessEffectors::SetCurrentFactor(int id, float factor)
{
    Effector* e = Find(id);
    if (!e)
        return false;
    e->factor = factor;
    e->destFactor = factor;
    return true;
}

const PostProcessInfo& PostProcessEffectors::Update(float timeGlobal, float dt)
{
    const PostProcessInfo identity;
    PostProcessInfo sum;
    bool any = false;
    for (auto it = effectors.begin(); it != effectors.end();)
    {
        Effector& e = *it;
        // CPostprocessAnimator::Valid / Process.
        if (e.cyclic)
            e.lifeTime = 100000.0f;
        bool alive = e.cyclic || e.lifeTime > 0.0f;
        if (alive)
        {
            e.lifeTime -= dt;
            if (e.startTime < 0.0f)
                e.startTime = timeGlobal;
            const float length = e.animation->Length();
            if (e.cyclic && timeGlobal - e.startTime > length)
                e.startTime += length;
            const PostProcessInfo to = e.animation->Evaluate(timeGlobal - e.startTime);
            if (e.stopping)
                e.factor -= dt * e.factorSpeed;
            else
                e.factor += e.factorSpeed * dt * (e.destFactor - e.factor);
            e.factor = std::clamp(e.factor, 0.0001f, 1.0f);
            const float f = e.factor;
            // SPPInfo::lerp from the identity, summed as CCameraManager does (add, then less the identity).
            sum.dualityH += to.dualityH * f;
            sum.dualityV += to.dualityV * f;
            sum.gray += to.gray * f;
            sum.blur += to.blur * f;
            sum.noiseIntensity = std::max(sum.noiseIntensity, to.noiseIntensity);
            sum.noiseGrain = any ? std::max(sum.noiseGrain, to.noiseGrain) : to.noiseGrain;
            sum.noiseFps = any ? std::max(sum.noiseFps, to.noiseFps) : to.noiseFps;
            for (std::size_t i = 0; i < 3; ++i)
            {
                sum.colorBase[i] += (to.colorBase[i] - identity.colorBase[i]) * f;
                sum.colorGray[i] += (to.colorGray[i] - identity.colorGray[i]) * f;
                sum.colorAdd[i] += (to.colorAdd[i] - identity.colorAdd[i]) * f;
            }
            if (!to.colorMap1.empty())
            {
                const float influence = to.colorMapInfluence * f;
                if (!sum.colorMap1.empty())
                {
                    sum.colorMap2 = to.colorMap1;
                    const float total = sum.colorMapInfluence + influence;
                    sum.colorMapInterpolate = total > 0.0f ? 1.0f - sum.colorMapInfluence / total : 0.0f;
                }
                else
                {
                    sum.colorMap1 = to.colorMap1;
                    sum.colorMapInterpolate = 0.0f;
                }
                sum.colorMapInfluence = std::max(sum.colorMapInfluence, influence);
            }
            any = true;
            if (std::fabs(e.factor - 0.0001f) < 1e-5f)
                alive = false; // faded to nothing
        }
        if (alive)
            ++it;
        else
            it = effectors.erase(it);
    }
    current = any ? sum : identity;
    return current;
}
} // namespace noolith::game
