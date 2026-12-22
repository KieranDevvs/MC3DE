// Plays the engine's mixed sound (PC-09): interleaved stereo pieces from the engine's worker, silence when there are none.

class Mc3Sound extends AudioWorkletProcessor {
  queue = [];
  at = 0;
  played = 0;
  told = 0;

  engine = null;

  constructor() {
    super();
    // The page hands over the port to the engine's worker.
    this.port.onmessage = ({ data: { engine } }) => {
      this.engine = engine;
      engine.onmessage = ({ data }) => this.queue.push(data);
    };
  }

  process(_, [[left, right]]) {
    for (let i = 0; i < left.length && this.queue.length; i++) {
      const piece = this.queue[0];
      left[i] = piece[this.at];
      if (right) right[i] = piece[this.at + 1];
      this.at += 2;
      this.played++;
      if (this.at >= piece.length) {
        this.queue.shift();
        this.at = 0;
      }
    }
    if (this.played - this.told >= 256) {
      this.told = this.played;
      this.engine?.postMessage(this.played);
    }
    return true;
  }
}

registerProcessor("mc3-sound", Mc3Sound);
