function run(){const m=new Set();for(let i=0;i<100000;i++)m.add(i*7);let s=0;for(const v of m)s+=v;globalThis.held=m;return s+(m.has(49)?1:0);}run()
