function run(){const a=[];for(let i=0;i<80000;i++)a.push({x:i,y:i*2,z:null});let s=0;for(let i=0;i<a.length;i++)s+=a[i].x+a[i].y;globalThis.held=a;return s;}run()
