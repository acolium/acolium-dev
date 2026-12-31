function run(){const a=[];for(let i=0;i<3000;i++)a.push(i);let s=0;for(let i=0;i<4000;i++){a.splice(1500,1);a.splice(1500,0,i);s+=a.length;}return s;}run()
