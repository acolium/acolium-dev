function run(){const m=new Map();for(let i=0;i<60000;i++)m.set('k'+i,i);let s=0;for(let i=0;i<60000;i++)s+=m.get('k'+i);globalThis.held=m;return s;}run()
