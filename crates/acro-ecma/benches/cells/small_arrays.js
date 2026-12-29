function run(){const a=[];for(let i=0;i<60000;i++)a.push([i,i+1,i+2]);let s=0;for(const [x,y] of a)s+=x+y;globalThis.held=a;return s;}run()
