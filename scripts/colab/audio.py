import os, subprocess, sys

os.makedirs(os.path.dirname(out_path) or '/content', exist_ok=True)
if task == 'stems' or model == 'demucs':
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'demucs==4.0.1'])
    subprocess.check_call([sys.executable, '-m', 'demucs', '-n', 'htdemucs', '-o', '/content/stems_out', inp])
    subprocess.check_call(['tar', '-czf', out_path, '-C', '/content/stems_out', '.'])
elif model == 'chatterbox':
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'chatterbox-tts', 'torchaudio'])
    import torchaudio as ta
    from chatterbox.tts import ChatterboxTTS
    tts = ChatterboxTTS.from_pretrained(device='cuda')
    wav = tts.generate(prompt, audio_prompt_path=inp if inp else None)
    ta.save(out_path, wav, tts.sr)
elif model == 'f5_tts':
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'f5-tts'])
    cmd = ['f5-tts_infer-cli', '--gen_text', prompt, '--output_dir', os.path.dirname(out_path), '--output_file', os.path.basename(out_path)]
    if inp:
        cmd += ['--ref_audio', inp]
    subprocess.check_call(cmd)
elif model == 'ace_step':
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'ace-step'])
    subprocess.check_call(['acestep', '--prompt', prompt, '--audio_duration', str(dur), '--output_path', out_path])
elif model == 'audiogen':
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'audiocraft', 'torchaudio'])
    import torchaudio
    from audiocraft.models import AudioGen
    ag = AudioGen.get_pretrained('facebook/audiogen-medium')
    ag.set_generation_params(duration=dur)
    wav = ag.generate([prompt])[0].cpu()
    torchaudio.save(out_path, wav, ag.sample_rate)
else:
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'diffusers', 'transformers', 'accelerate', 'soundfile'])
    import soundfile as sf, torch
    from diffusers import StableAudioPipeline
    pipe = StableAudioPipeline.from_pretrained('stabilityai/stable-audio-open-1.0', torch_dtype=torch.float16).to('cuda')
    audio = pipe(prompt, audio_end_in_s=float(dur), num_inference_steps=100).audios[0].T.float().cpu().numpy()
    sf.write(out_path, audio, pipe.vae.sampling_rate)
if not os.path.isfile(out_path) or not os.path.getsize(out_path):
    raise RuntimeError("No audio file was produced")
print('COCKPIT_COLAB_AUDIO_OK:' + out_path)
