function run(){let c=0;outer:for(let i=2;i<6000;i++){for(let j=2;j*j<=i;j++)if(i%j===0)continue outer;c++;}return c;}run()
