// كل خيط بيمشي بسلسلة فوضوية (x*x + c): أي بت غلط بيغيّر الجواب كله
RWStructuredBuffer<uint> Answer : register(u0);
cbuffer Work : register(b0) { uint Rounds; uint3 Unused; };

[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    float4 start = float4(id.x & 255, id.x >> 8, id.x % 251, id.x % 241) / 256.0;
    float4 a = start - 0.5, b = start * 0.9 - 0.4, c = start * 0.8 - 0.3, d = start * 0.7 - 0.2;
    for (uint i = 0; i < Rounds; i++)
    {
        [unroll] for (uint k = 0; k < 8; k++)
        {
            a = mad(a, a, -1.9);
            b = mad(b, b, -1.89);
            c = mad(c, c, -1.88);
            d = mad(d, d, -1.87);
        }
    }
    uint4 h = asuint(a) ^ asuint(b) * 3 ^ asuint(c) * 5 ^ asuint(d) * 7;
    Answer[id.x] = h.x ^ h.y * 11 ^ h.z * 13 ^ h.w * 17;
}
