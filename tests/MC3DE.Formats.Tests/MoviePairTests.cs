using MC3DE.Formats.Audio;
using MC3DE.Formats.Imaging;

namespace MC3DE.Formats.Tests;

public class MoviePairTests
{
    [Fact]
    public void Resume_requires_a_complete_index_video_and_audio()
    {
        using var video = new MemoryStream();
        using var audio = new MemoryStream();
        MovieFrames.Write(video, 16, 16, 30, 1, [255, 216, 255, 218, 0, 2, 255, 217]);
        WavWriter.Write(audio, [0, 0], 48000, 2);
        byte[] v = video.ToArray(), a = audio.ToArray();
        static bool Valid(byte[] v, byte[] a) => MovieFrames.CompletePair(new MemoryStream(v), new MemoryStream(a));
        Assert.True(Valid(v, a));
        Assert.False(Valid(v[..^1], a));
        Assert.False(Valid(v, a[..^1]));
        Assert.False(Valid(v[..24], a));
        v[24]++;
        Assert.False(Valid(v, a));
    }
}
