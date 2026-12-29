function run(){let o={a:1,b:2},s=0;for(let i=0;i<30000;i++){const n={...o,c:i};s+=n.c+n.a;}return s;}run()
